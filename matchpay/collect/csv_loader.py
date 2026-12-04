"""C1/C2 connectors: CSV statement (per-bank profile), invoices and customers.

Read-only: files are parsed, never modified. Every bank line gets a stable `line_id`
built from the file hash and its position, so two genuine identical payments on the
same day both survive, and re-importing the same file is detected (plan §18.1).
"""
from __future__ import annotations

import csv
import hashlib
import io
from dataclasses import dataclass, field
from datetime import date, datetime
from decimal import Decimal, InvalidOperation
from pathlib import Path

import yaml

from matchpay.organize import normalize as nz
from matchpay.schema import DimCustomer, FactBankLine, FactInvoice

PROFILE_DIR = Path(__file__).parent / "profiles"


class ValidationError(ValueError):
    def __init__(self, problems: list[str]):
        super().__init__("; ".join(problems[:5]) + (f" (+{len(problems) - 5} more)" if len(problems) > 5 else ""))
        self.problems = problems


@dataclass
class ImportResult:
    lines: list[FactBankLine]
    file_hash: str
    profile: str
    warnings: list[str] = field(default_factory=list)


def load_profile(name: str) -> dict:
    p = PROFILE_DIR / f"{name}.yaml"
    if not p.exists():
        raise ValueError(f"unknown bank profile '{name}' (available: {', '.join(list_profiles())})")
    return yaml.safe_load(p.read_text(encoding="utf-8"))


def list_profiles() -> list[str]:
    return sorted(p.stem for p in PROFILE_DIR.glob("*.yaml"))


def _decode(raw: bytes, preferred: str) -> str:
    for enc in (preferred, "utf-8-sig", "cp1256", "latin-1"):
        try:
            return raw.decode(enc)
        except UnicodeDecodeError:
            continue
    raise ValidationError(["file encoding not recognised"])


def detect_profile(raw: bytes) -> str:
    """Pick the profile whose expected header columns all appear in the first line."""
    for name in list_profiles():
        prof = load_profile(name)
        text = _decode(raw[:4096], prof["encoding"])
        header = text.splitlines()[0] if text else ""
        cols = [c for c in prof["columns"].values()]
        if all(c in header for c in cols) and prof["delimiter"] in header:
            return name
    raise ValidationError(["no bank profile matches this file's header; add one in matchpay/collect/profiles/"])


def parse_amount(text: str, decimal: str = ".", thousands: str = "") -> int:
    """'1 245 000,00' -> 124500000 centimes. Exact (Decimal), never float."""
    s = (text or "").strip().replace(" ", " ")
    if not s:
        return 0
    if thousands:
        s = s.replace(thousands, "")
    s = s.replace(" ", "")
    if decimal != ".":
        s = s.replace(".", "").replace(decimal, ".")
    try:
        return int((Decimal(s) * 100).quantize(Decimal("1")))
    except InvalidOperation as e:
        raise ValueError(f"bad amount '{text}'") from e


def load_statement(source: Path | bytes, profile: str | None = None, source_name: str = "") -> ImportResult:
    raw = source.read_bytes() if isinstance(source, Path) else source
    source_name = source_name or (source.name if isinstance(source, Path) else "upload.csv")
    profile = profile or detect_profile(raw)
    prof = load_profile(profile)
    text = _decode(raw, prof["encoding"])
    file_hash = hashlib.sha256(raw).hexdigest()[:16]
    reader = csv.DictReader(io.StringIO(text), delimiter=prof["delimiter"])
    cols = prof["columns"]
    missing = [c for c in cols.values() if c not in (reader.fieldnames or [])]
    if missing:
        raise ValidationError([f"missing column '{c}' for profile {profile}" for c in missing])
    lines, problems = [], []
    for pos, row in enumerate(reader):
        rowno = pos + 2
        try:
            d = datetime.strptime(row[cols["date"]].strip(), prof["date_format"]).date()
        except ValueError:
            problems.append(f"row {rowno}: bad date '{row[cols['date']]}'")
            continue
        try:
            if "amount" in cols:
                amt = parse_amount(row[cols["amount"]], prof["decimal"], prof["thousands"])
            else:
                amt = parse_amount(row[cols["credit"]], prof["decimal"], prof["thousands"]) - \
                      parse_amount(row[cols["debit"]], prof["decimal"], prof["thousands"])
        except ValueError as e:
            problems.append(f"row {rowno}: {e}")
            continue
        label = (row[cols["label"]] or "").strip()
        lines.append(FactBankLine(
            line_id=hashlib.sha256(f"{file_hash}:{pos}".encode()).hexdigest()[:12],
            date=d, amount=amt, label_raw=label, bank=prof["bank"],
            reference=(row.get(cols.get("reference", ""), "") or "").strip(),
            cheque_no=nz.extract_cheque_no(label), source_file=source_name, position=pos,
            label_clean=nz.clean(label),
        ))
    if problems:
        raise ValidationError(problems)
    if not lines:
        raise ValidationError(["statement has no lines"])
    warnings = []
    seen = {}
    for l in lines:  # same date+amount+label twice is legal (two real payments) but worth a look
        k = (l.date, l.amount, l.label_raw)
        if k in seen:
            warnings.append(f"rows {seen[k] + 2} and {l.position + 2} are identical; both kept (two payments?)")
        seen[k] = l.position
    return ImportResult(lines=lines, file_hash=file_hash, profile=profile, warnings=warnings)


def _read_csv(source: Path | bytes) -> list[dict]:
    raw = source.read_bytes() if isinstance(source, Path) else source
    text = _decode(raw, "utf-8")
    sample = text[:2048]
    delim = ";" if sample.count(";") > sample.count(",") else ","
    return list(csv.DictReader(io.StringIO(text), delimiter=delim))


def _amount_any(s: str) -> int:
    s = (s or "").strip()
    if "," in s and "." not in s:
        return parse_amount(s, ",", " ")
    return parse_amount(s.replace(" ", ""), ".", ",")


INVOICE_COLUMNS = ["invoice_no", "customer_key", "date", "due_date", "amount", "residual"]
CUSTOMER_COLUMNS = ["customer_key", "name"]


def load_invoices(source: Path | bytes) -> list[FactInvoice]:
    rows = _read_csv(source)
    if not rows:
        raise ValidationError(["invoice file is empty"])
    missing = [c for c in INVOICE_COLUMNS if c not in rows[0]]
    if missing:
        raise ValidationError([f"invoices: missing column '{c}'" for c in missing])
    out, problems = [], []
    for n, r in enumerate(rows):
        try:
            out.append(FactInvoice(
                invoice_no=r["invoice_no"].strip(), customer_key=r["customer_key"].strip(),
                date=date.fromisoformat(r["date"].strip()), due_date=date.fromisoformat(r["due_date"].strip()),
                amount=_amount_any(r["amount"]), residual=_amount_any(r["residual"]),
            ))
        except ValueError as e:
            problems.append(f"invoices row {n + 2}: {e}")
    if problems:
        raise ValidationError(problems)
    return out


def load_customers(source: Path | bytes) -> list[DimCustomer]:
    rows = _read_csv(source)
    if not rows:
        raise ValidationError(["customer file is empty"])
    missing = [c for c in CUSTOMER_COLUMNS if c not in rows[0]]
    if missing:
        raise ValidationError([f"customers: missing column '{c}'" for c in missing])
    return [DimCustomer(customer_key=r["customer_key"].strip(), name=r["name"].strip(),
                        aliases=[a for a in (r.get("aliases") or "").split("|") if a.strip()],
                        ref=(r.get("ref") or "").strip()) for r in rows]
