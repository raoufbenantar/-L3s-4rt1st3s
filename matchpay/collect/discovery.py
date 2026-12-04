"""Data collection engine (pillar "Collect"): discover candidate data files on the local machine,
classify them from their header only, and PROPOSE them. Nothing is ingested until an admin approves.

Rules (plan §18.3, decision F5):
- Scans only the roots listed in config/sources.yaml (the admin's allowlist); hidden/system folders skipped.
- Reads at most the first bytes / first row of each file to classify it; full content is read only after approval.
- Never writes, moves or deletes anything. Every scan and approval is logged by the API.
- Google Sheets: a sheet exported as .xlsx or .csv into an allowed folder is handled today; a direct
  read-only Drive connector is a next step (not built).
"""
from __future__ import annotations

import csv
import hashlib
import io
import os
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path

import yaml

from . import csv_loader

ROOT = Path(__file__).resolve().parents[2]
SOURCES = ROOT / "config" / "sources.yaml"
SKIP_DIRS = {".git", "node_modules", ".venv", "venv", "__pycache__", "AppData", "Library", ".cache", "build", "dist"}
TABULAR = {".csv", ".txt", ".xlsx", ".xlsm"}
DOCS = {".pdf", ".png", ".jpg", ".jpeg"}


@dataclass
class Candidate:
    id: str
    path: str
    name: str
    folder: str
    ext: str
    size: int
    modified: str
    kind: str                    # bank_statement | invoices | customers | document_pdf | image | unknown
    confidence: float
    reason: str
    ingestible: bool
    profile: str = ""
    columns: list[str] = field(default_factory=list)

    def to_dict(self) -> dict:
        return asdict(self)


def load_sources() -> dict:
    cfg = yaml.safe_load(SOURCES.read_text(encoding="utf-8")) if SOURCES.exists() else {}
    env = os.environ.get("MATCHPAY_SCAN_ROOTS")
    if env:
        cfg["roots"] = [r for r in env.split(os.pathsep) if r]
    cfg.setdefault("roots", ["data/inbox"])
    cfg.setdefault("max_depth", 4)
    cfg.setdefault("max_files", 500)
    cfg.setdefault("max_bytes", 50_000_000)
    cfg.setdefault("enabled", True)
    return cfg


class CollectionDisabled(RuntimeError):
    """Kill switch: the admin turned collection off (config or runtime)."""


_RUNTIME_OFF = {"off": False, "by": "", "at": ""}


def set_enabled(enabled: bool, by: str) -> dict:
    _RUNTIME_OFF.update(off=not enabled, by=by, at=time.strftime("%Y-%m-%dT%H:%M:%S"))
    return state()


def state() -> dict:
    cfg_on = bool(load_sources()["enabled"])
    return {"enabled": cfg_on and not _RUNTIME_OFF["off"], "config_enabled": cfg_on,
            "switched_off_by": _RUNTIME_OFF["by"] if _RUNTIME_OFF["off"] else "", "at": _RUNTIME_OFF["at"]}


def _guard() -> None:
    if not state()["enabled"]:
        raise CollectionDisabled("collection is switched off by the administrator")


def resolve_root(r: str) -> Path:
    p = Path(os.path.expanduser(r))
    return (p if p.is_absolute() else ROOT / p).resolve()


def _fid(path: Path) -> str:
    return hashlib.sha256(str(path).encode()).hexdigest()[:12]


def xlsx_rows(source: Path | bytes, max_rows: int | None = None) -> list[list[str]]:
    """First sheet of an Excel file as text rows (read-only)."""
    from openpyxl import load_workbook
    wb = load_workbook(io.BytesIO(source) if isinstance(source, bytes) else source, read_only=True, data_only=True)
    ws = wb.worksheets[0]
    rows = []
    for i, row in enumerate(ws.iter_rows(values_only=True)):
        if max_rows is not None and i >= max_rows:
            break
        rows.append(["" if v is None else (v.isoformat()[:10] if hasattr(v, "isoformat") else str(v)) for v in row])
    wb.close()
    return rows


def xlsx_to_csv_bytes(source: Path | bytes) -> bytes:
    buf = io.StringIO()
    w = csv.writer(buf)
    for r in xlsx_rows(source):
        if any(c.strip() for c in r):
            w.writerow(r)
    return buf.getvalue().encode("utf-8")


def _header(path: Path) -> tuple[list[str], bytes]:
    if path.suffix.lower() in (".xlsx", ".xlsm"):
        rows = xlsx_rows(path, max_rows=1)
        return (rows[0] if rows else []), b""
    with open(path, "rb") as f:
        head = f.read(4096)
    text = None
    for enc in ("utf-8-sig", "cp1256", "latin-1"):
        try:
            text = head.decode(enc)
            break
        except UnicodeDecodeError:
            continue
    first = (text or "").splitlines()[0] if text else ""
    delim = ";" if first.count(";") > first.count(",") else ","
    return [c.strip() for c in first.split(delim)], head


def _norm(cols: list[str]) -> set[str]:
    import unicodedata
    out = set()
    for c in cols:
        c = "".join(ch for ch in unicodedata.normalize("NFKD", c) if not unicodedata.combining(ch)).lower().strip()
        out.add(c)
    return out


def classify(path: Path) -> tuple[str, float, str, bool, str, list[str]]:
    ext = path.suffix.lower()
    name = path.name.lower()
    if ext in DOCS:
        if ext == ".pdf":
            hint = "relevé" if any(k in name for k in ("releve", "relevé", "statement", "extrait")) else \
                   "facture" if any(k in name for k in ("facture", "invoice")) else "document"
            return "document_pdf", 0.5, f"PDF ({hint}) : extraction de tableau/OCR = prochaine version", False, "", []
        return "image", 0.3, "image : OCR local = prochaine version", False, "", []
    if ext not in TABULAR:
        return "unknown", 0.0, "format non pris en charge", False, "", []
    try:
        cols, head = _header(path)
    except Exception as e:  # unreadable file: report, never crash the scan
        return "unknown", 0.0, f"illisible ({type(e).__name__})", False, "", []
    if head:
        try:
            prof = csv_loader.detect_profile(head)
            return "bank_statement", 0.95, f"en-tête reconnu : profil bancaire « {prof} »", True, prof, cols
        except csv_loader.ValidationError:
            pass
    n = _norm(cols)
    inv_need = {c.lower() for c in csv_loader.INVOICE_COLUMNS}
    cust_need = {c.lower() for c in csv_loader.CUSTOMER_COLUMNS}
    if inv_need <= n:
        return "invoices", 0.95, "colonnes factures complètes (n°, client, dates, montant, reste)", True, "", cols
    if cust_need <= n and not ({"invoice_no", "amount"} & n):
        return "customers", 0.9, "colonnes clients (clé, nom, alias)", True, "", cols
    if any(k in n for k in ("libelle", "label", "debit", "credit")) and any(k in n for k in ("date", "date operation")):
        return "bank_statement", 0.5, "ressemble à un relevé, format bancaire inconnu : profil à créer", False, "", cols
    if any("facture" in c or "invoice" in c for c in n):
        return "invoices", 0.4, "ressemble à des factures, colonnes à mapper", False, "", cols
    return "unknown", 0.1, "aucun schéma reconnu", False, "", cols


def discover(roots: list[str] | None = None) -> dict:
    _guard()
    cfg = load_sources()
    roots = roots or cfg["roots"]
    t0 = time.time()
    out: list[Candidate] = []
    scanned = 0
    for r in roots:
        base = resolve_root(r)
        if not base.is_dir():
            continue
        for dirpath, dirnames, filenames in os.walk(base):
            depth = len(Path(dirpath).relative_to(base).parts)
            dirnames[:] = [d for d in dirnames if not d.startswith(".") and d not in SKIP_DIRS and depth < cfg["max_depth"]]
            for fn in sorted(filenames):
                if fn.startswith(".") or scanned >= cfg["max_files"]:
                    continue
                p = Path(dirpath) / fn
                ext = p.suffix.lower()
                if ext not in TABULAR | DOCS:
                    continue
                scanned += 1
                st = p.stat()
                if st.st_size > cfg["max_bytes"]:
                    continue
                kind, conf, reason, ok, prof, cols = classify(p)
                out.append(Candidate(_fid(p), str(p), fn, str(Path(dirpath).relative_to(base)) or ".", ext, st.st_size,
                                     time.strftime("%Y-%m-%d %H:%M", time.localtime(st.st_mtime)),
                                     kind, conf, reason, ok, prof, cols[:12]))
    out.sort(key=lambda c: (-c.confidence, c.kind, c.name))
    best = {}
    for k in ("bank_statement", "invoices", "customers"):
        cands = [c for c in out if c.kind == k and c.ingestible]
        if cands:
            best[k] = max(cands, key=lambda c: (c.confidence, c.modified)).id
    return {"roots": [str(resolve_root(r)) for r in roots], "scanned": scanned, "seconds": round(time.time() - t0, 3),
            "candidates": [c.to_dict() for c in out], "proposal": best}


def read_approved(path: str) -> bytes:
    """Full read, only for a file the admin approved. Excel is converted to CSV for the loaders."""
    _guard()
    p = Path(path).resolve()
    allowed = [resolve_root(r) for r in load_sources()["roots"]]
    if not any(p == a or a in p.parents for a in allowed):
        raise PermissionError("file outside the allowed folders")
    if p.suffix.lower() in (".xlsx", ".xlsm"):
        return xlsx_to_csv_bytes(p)
    return p.read_bytes()
