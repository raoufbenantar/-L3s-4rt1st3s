"""MatchPay local API (FastAPI). Runs on the customer's machine; no outbound network calls.

    uvicorn matchpay.api:app --port 8000
Serves the built SvelteKit app from web/build when present.
"""
from __future__ import annotations

import csv

import copy
import hashlib
import json
import os
import time
from dataclasses import asdict
from pathlib import Path

from fastapi import FastAPI, File, Form, HTTPException, UploadFile
from fastapi.responses import FileResponse, JSONResponse, Response
from fastapi.staticfiles import StaticFiles
from pydantic import BaseModel

from matchpay.collect.csv_loader import (ValidationError, list_profiles, load_customers, load_invoices,
                                         load_statement)
from matchpay.extensions.bank_match import export
from matchpay.extensions.bank_match.ledger import reconcile
from matchpay.extensions.bank_match.model import MatchModel
from matchpay.extensions.bank_match.pipeline import BankMatch, ModelIdentifier, load_config
from matchpay.organize.store import Store
from matchpay.runner import list_processes, run_processes
from matchpay.collect import discovery
from matchpay.schema import Allocation, DimCustomer, FactBankLine, FactInvoice, FactPaymentMatch
from matchpay.vps_proof import build_vps_proof

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
DEMO_SETS = {
    "demo": "Grossiste démo, export CSV standard",
    "demo2": "Second grossiste, export point-virgule, Windows-1256",
    "vps": "Test live VPS (5 canaux, cp1256 + XLSX, 10 lignes)",
}


class Workspace:
    def __init__(self):
        self.store = Store(Path(os.environ.get("MATCHPAY_DB", DATA / "matchpay.db")))
        self.cfg, self.cfg_version = load_config()
        self.model = None
        self.clear()

    def clear(self):
        self.customers: dict[str, DimCustomer] = {}
        self.invoices: list[FactInvoice] = []
        self.lines: list[FactBankLine] = []
        self.matches: dict[str, FactPaymentMatch] = {}
        self.meta: dict = {"source": None, "profile": None, "warnings": [], "imported_at": None, "ran_at": None}

    def get_model(self) -> MatchModel:
        if self.model is None:
            self.model = MatchModel.load()
        return self.model

    def load(self, customers, invoices, stmt, source: str):
        known = {c.customer_key for c in customers}
        orphan = sorted({i.customer_key for i in invoices if i.customer_key not in known})
        if orphan:
            raise ValidationError([f"invoices reference unknown customers: {', '.join(orphan[:5])}"])
        if any(i.residual > i.amount or i.residual < 0 for i in invoices):
            raise ValidationError(["an invoice has a residual larger than its amount or negative"])
        self.clear()
        self.customers = {c.customer_key: c for c in customers}
        self.invoices = invoices
        self.lines = stmt.lines
        batch = f"{stmt.file_hash}-{int(time.time())}"
        credits = sum(l.amount for l in stmt.lines if l.amount > 0)
        debits = -sum(l.amount for l in stmt.lines if l.amount < 0)
        checks = {
            "rows_parsed": len(stmt.lines), "date_from": min(l.date for l in stmt.lines).isoformat(),
            "date_to": max(l.date for l in stmt.lines).isoformat(), "credits": credits / 100, "debits": debits / 100,
            "identical_line_warnings": len(stmt.warnings), "customers": len(customers),
            "open_invoices": sum(1 for i in invoices if i.residual > 0), "orphan_invoices": 0,
        }
        seen_before = [r for r in self.store.lineage_rows() if r["file_hash"] == stmt.file_hash]
        self.meta.update(source=source, profile=stmt.profile, warnings=stmt.warnings, imported_at=time.strftime("%Y-%m-%dT%H:%M:%S"),
                         file_hash=stmt.file_hash, batch=batch, checks=checks, reimport=bool(seen_before))
        self.store.reset()
        self.store.save_master(customers, invoices)
        self.store.save_lines(stmt.lines, batch)
        self.store.lineage(batch, "bank_statement", source, stmt.file_hash, stmt.profile, len(stmt.lines), checks)
        self.store.audit("system", "import", source, {"lines": len(stmt.lines), "profile": stmt.profile, "file_hash": stmt.file_hash})

    def run(self, actor: str):
        if not self.lines:
            raise HTTPException(400, "import a statement first")
        ident = ModelIdentifier(self.get_model(), margin=self.cfg["matching"]["margin_top2"],
                                min_p=self.cfg["matching"]["min_probability"], k=self.cfg["matching"]["candidates_per_line"],
                                near_twin_review=bool(self.cfg["matching"].get("near_twin_review", False)))
        # Business modular processing: the company's active processes, module by module (matchpay/runner.py).
        rr = run_processes(self.lines, list(self.customers.values()), self.invoices, ident, self.cfg, self.cfg_version)
        res = rr.matches
        self.matches = {m.line_id: m for m in res}
        self.meta["ran_at"] = time.strftime("%Y-%m-%dT%H:%M:%S")
        self.meta["run_seconds"] = round(rr.seconds, 2)
        self.meta["trace"] = rr.trace
        self.store.save_lines(self.lines, self.meta.get("batch", ""))
        self.store.save_matches(res)
        self.store.audit(actor, "run_match", ",".join(self.cfg.get("processes", [])),
                         {"lines": len(res), "config_version": self.cfg_version, "seconds": self.meta["run_seconds"],
                          "modules": len(rr.trace), "ledger_ok": rr.ledger_ok})

    def available(self, invoice_no: str, exclude_line: str) -> int:
        inv = next((i for i in self.invoices if i.invoice_no == invoice_no), None)
        if inv is None:
            return 0
        used = sum(a.amount for m in self.matches.values() if m.line_id != exclude_line and m.status != "rejected"
                   and m.band != "event" for a in m.allocations if a.invoice_no == invoice_no)
        return inv.residual - used


W = Workspace()
# docs_url/redoc_url disabled: Swagger UI and ReDoc load assets from a CDN, which would break "no external calls".
app = FastAPI(title="MatchPay", version="0.1.0", docs_url=None, redoc_url=None, openapi_url="/api/openapi.json")


def _err(e: ValidationError):
    raise HTTPException(422, {"message": str(e), "problems": e.problems})


def _line_view(l: FactBankLine) -> dict:
    m = W.matches.get(l.line_id)
    c = W.customers.get(m.customer_key) if m and m.customer_key else None
    return dict(line_id=l.line_id, date=l.date.isoformat(), amount=l.amount / 100, label=l.label_raw, line_type=l.line_type,
                cheque_no=l.cheque_no, row=l.position + 2,
                band=m.band if m else None, status=m.status if m else None, method=m.method if m else None,
                confidence=m.confidence if m else None, customer_key=m.customer_key if m else None,
                customer_name=c.name if c else None, allocations=[asdict(a) | {"amount": a.amount / 100} for a in (m.allocations if m else [])],
                flags=m.flags if m else [], reasons=m.reasons if m else [])


# ------------------------------------------------------------------------------------------- API
@app.get("/api/health")
def health():
    model_ok = (ROOT / "models" / "bank_match.joblib").exists()
    return {"ok": True, "model": model_ok, "config_version": W.cfg_version, "external_calls": False,
            "profiles": list_profiles()}


@app.get("/api/sources/state")
def sources_state():
    return discovery.state()


class SwitchIn(BaseModel):
    enabled: bool
    user: str = "admin"


@app.post("/api/sources/switch")
def sources_switch(sw: SwitchIn):
    """Kill switch: the admin stops (or restarts) all folder collection at once."""
    st = discovery.set_enabled(sw.enabled, sw.user)
    W.store.audit(sw.user, "sources:switch", "collect", {"enabled": sw.enabled})
    return st


@app.get("/api/sources/scan")
def sources_scan(user: str = "admin"):
    """Collection engine: scan the allowlisted folders, classify files from their headers, propose a set."""
    try:
        r = discovery.discover()
    except discovery.CollectionDisabled as e:
        raise HTTPException(423, str(e))
    W.meta["scan"] = r
    W.store.audit(user, "sources:scan", ";".join(r["roots"]), {"scanned": r["scanned"], "candidates": len(r["candidates"]),
                                                              "proposal": r["proposal"]})
    return r


class ApproveIn(BaseModel):
    statement: str
    invoices: str
    customers: str
    user: str = "admin"


@app.post("/api/sources/approve")
def sources_approve(a: ApproveIn):
    """The admin approves three discovered files; only now are they read in full and ingested."""
    scan = W.meta.get("scan") or discovery.discover()
    by_id = {c["id"]: c for c in scan["candidates"]}
    picked = {}
    for role, fid, kind in (("statement", a.statement, "bank_statement"), ("invoices", a.invoices, "invoices"),
                            ("customers", a.customers, "customers")):
        c = by_id.get(fid)
        if c is None or not c["ingestible"] or c["kind"] != kind:
            raise HTTPException(400, f"{role}: choose an ingestible '{kind}' file from the last scan")
        picked[role] = c
    try:
        stmt = load_statement(discovery.read_approved(picked["statement"]["path"]), picked["statement"]["profile"] or None,
                              picked["statement"]["name"])
        W.load(load_customers(discovery.read_approved(picked["customers"]["path"])),
               load_invoices(discovery.read_approved(picked["invoices"]["path"])), stmt,
               f"{picked['statement']['folder']}/{picked['statement']['name']} (SYNTHETIC inbox)")
    except ValidationError as e:
        _err(e)
    except PermissionError as e:
        raise HTTPException(403, str(e))
    except discovery.CollectionDisabled as e:
        raise HTTPException(423, str(e))
    W.store.audit(a.user, "sources:approve", "collect", {k: v["path"] for k, v in picked.items()})
    return status()


@app.get("/api/processes")
def processes():
    """L2 business processes available and active, with the L1 modules they chain, plus the last run's trace."""
    active = W.cfg.get("processes", [])
    return {"modules": list(BankMatch.MODULES) + ["verify_ledger"], "active": active,
            "processes": [{**p, "active": p["name"] in active} for p in list_processes()],
            "last_trace": W.meta.get("trace", [])}


@app.get("/api/datasets")
def datasets():
    out = []
    for k, v in DEMO_SETS.items():
        if k == "vps":
            avail = (DATA / "vps-inbox" / "Banque" / "releve_decembre_compte001.csv").exists()
        else:
            avail = (DATA / k / "statement.csv").exists()
        out.append({"id": k, "title": v, "available": avail})
    return out


@app.post("/api/import/demo/{name}")
def import_demo(name: str):
    if name not in DEMO_SETS:
        raise HTTPException(404, "unknown demo dataset")
    try:
        if name == "vps":
            d = DATA / "vps-inbox"
            stmt = load_statement(d / "Banque" / "releve_decembre_compte001.csv")
            invs = load_invoices(d / "Compta" / "factures_ouvertes.csv")
            custs = load_customers(discovery.xlsx_to_csv_bytes(d / "Drive" / "Suivi encaissements (2).xlsx"))
            W.load(custs, invs, stmt, "vps/releve_decembre_compte001.csv (SYNTHETIC)")
        else:
            d = DATA / name
            W.load(load_customers(d / "customers.csv"), load_invoices(d / "invoices.csv"),
                   load_statement(d / "statement.csv"), f"{name}/statement.csv (SYNTHETIC)")
    except ValidationError as e:
        _err(e)
    return status()


@app.post("/api/import")
async def import_files(statement: UploadFile = File(...), invoices: UploadFile = File(...),
                       customers: UploadFile = File(...), profile: str = Form("")):
    try:
        stmt = load_statement(await statement.read(), profile or None, statement.filename or "statement.csv")
        W.load(load_customers(await customers.read()), load_invoices(await invoices.read()), stmt, statement.filename or "upload")
    except ValidationError as e:
        _err(e)
    return status()


class Actor(BaseModel):
    user: str = "comptable"


@app.post("/api/run")
def run(a: Actor = Actor()):
    W.run(a.user)
    return summary()


@app.get("/api/status")
def status():
    return {"loaded": bool(W.lines), "ran": bool(W.matches), **W.meta,
            "counts": {"lines": len(W.lines), "customers": len(W.customers), "invoices": len(W.invoices)}}


@app.get("/api/summary")
def summary():
    pay = [l for l in W.lines if W.matches.get(l.line_id) and W.matches[l.line_id].band not in ("not_customer", "event")]
    by_band, by_method, by_status = {}, {}, {}
    da = {"confident": 0, "review": 0, "unmatched": 0}
    for l in pay:
        m = W.matches[l.line_id]
        by_band[m.band] = by_band.get(m.band, 0) + 1
        k = m.method or "none"
        by_method[k] = by_method.get(k, 0) + 1
        by_status[m.status] = by_status.get(m.status, 0) + 1
        da[m.band] = da.get(m.band, 0) + l.amount
    approved_da = sum(l.amount for l in pay if W.matches[l.line_id].status in ("approved", "changed"))
    events = [m for m in W.matches.values() if m.band == "event"]
    return {
        "payments": len(pay), "by_band": by_band, "by_method": by_method, "by_status": by_status,
        "da": {k: v / 100 for k, v in da.items()}, "da_total": sum(l.amount for l in pay) / 100,
        "da_approved": approved_da / 100, "da_unapplied": (sum(l.amount for l in pay) - approved_da) / 100,
        "events": len(events), "events_pending": sum(1 for m in events if m.status == "proposed"),
        "not_customer": sum(1 for m in W.matches.values() if m.band == "not_customer"),
        "ran_at": W.meta.get("ran_at"), "run_seconds": W.meta.get("run_seconds"), "config_version": W.cfg_version,
    }


@app.get("/api/demo/proof")
def demo_proof():
    """What the invoice-number rule alone does on THIS statement versus MatchPay, plus the accuracy of
    the current proposals against the synthetic ground truth when the loaded dataset ships one."""
    pay = [l for l in W.lines if W.matches.get(l.line_id) and W.matches[l.line_id].band not in ("not_customer", "event")]
    def da(ls):
        return sum(l.amount for l in ls) / 100
    rule = [l for l in pay if W.matches[l.line_id].method == "rule"]
    proposed = [l for l in pay if W.matches[l.line_id].customer_key]
    confident = [l for l in pay if W.matches[l.line_id].band == "confident"]
    out = {
        "payments": len(pay), "da_total": da(pay),
        "rule_only": {"lines": len(rule), "da": da(rule)},
        "matchpay": {"proposed": len(proposed), "da_proposed": da(proposed), "confident": len(confident), "da_confident": da(confident)},
        "truth": None,
    }
    src = W.meta.get("source") or ""
    name = src.split("/")[0] if src.endswith("(SYNTHETIC)") else ""
    if name == "vps" or "releve_decembre_compte001.csv" in src:
        tp = ROOT / "eval" / "vps" / "build" / "truth_remote.json"
        if not tp.exists():
            tp = ROOT / "eval" / "vps" / "build" / "truth.json"
        if tp.exists():
            trows = json.loads(tp.read_text(encoding="utf-8")).get("lines", [])
            by_row = {int(r["row"]): r for r in trows}
            def score_vps(ls):
                ok = sum(1 for l in ls if W.matches[l.line_id].customer_key == (by_row.get(l.position + 2) or {}).get("customer"))
                return {"n": len(ls), "correct": ok}
            exact_ok = 0
            for l in W.lines:
                t = by_row.get(l.position + 2)
                m = W.matches.get(l.line_id)
                if not t or not m:
                    continue
                exp_invs = sorted(i[0] for i in (t.get("invoices") or []))
                got_invs = sorted(a.invoice_no for a in m.allocations)
                if m.customer_key == t.get("customer") and got_invs == exp_invs:
                    exact_ok += 1
            review = [l for l in pay if W.matches[l.line_id].band == "review" and W.matches[l.line_id].customer_key]
            out["truth"] = {
                "dataset": "vps", "rule": score_vps(rule), "confident": score_vps(confident),
                "review_top": score_vps(review),
                "exact": {"n": len(by_row), "correct": exact_ok},
                "note": "vérité terrain indépendante du VPS (truth_remote.json)",
            }
    else:
        tf = DATA / name / "truth.csv" if name in DEMO_SETS else None
        if tf and tf.exists():
            with open(tf, encoding="utf-8") as f:
                by_pos = {int(r["position"]): r["customer_key"] for r in csv.DictReader(f)}
            def score(ls):
                ok = sum(1 for l in ls if W.matches[l.line_id].customer_key == by_pos.get(l.position))
                return {"n": len(ls), "correct": ok}
            review = [l for l in pay if W.matches[l.line_id].band == "review" and W.matches[l.line_id].customer_key]
            out["truth"] = {"dataset": name, "rule": score(rule), "confident": score(confident), "review_top": score(review),
                            "note": "vérité synthétique connue pour la démo"}
    return out


@app.get("/api/lines")
def lines(band: str = "", status: str = "", q: str = ""):
    out = []
    for l in W.lines:
        v = _line_view(l)
        if band and v["band"] != band:
            continue
        if status and v["status"] != status:
            continue
        if q and q.lower() not in (v["label"] + " " + (v["customer_name"] or "")).lower():
            continue
        out.append(v)
    order = {"event": 0, "review": 1, "unmatched": 2, "confident": 3, "not_customer": 4, None: 5}
    out.sort(key=lambda v: (v["status"] != "proposed", order.get(v["band"], 5), -(v["amount"] or 0) * (1 - (v["confidence"] or 0))))
    return out


@app.get("/api/lines/{line_id}")
def line_detail(line_id: str):
    l = next((x for x in W.lines if x.line_id == line_id), None)
    if l is None:
        raise HTTPException(404, "line not found")
    m = W.matches.get(line_id)
    v = _line_view(l)
    v["candidates"] = [asdict(c) for c in (m.candidates if m else [])]
    keys = [c.customer_key for c in (m.candidates if m else [])]
    v["open_invoices"] = {
        ck: [dict(invoice_no=i.invoice_no, date=i.date.isoformat(), due_date=i.due_date.isoformat(), amount=i.amount / 100,
                  available=W.available(i.invoice_no, line_id) / 100)
             for i in W.invoices if i.customer_key == ck and i.residual > 0]
        for ck in keys}
    v["approved_by"] = m.approved_by if m else ""
    v["config_version"] = m.config_version if m else ""
    v["source"] = {"file": l.source_file, "row": l.position + 2, "bank": l.bank, "label_clean": l.label_clean}
    return v


@app.get("/api/customers")
def customers(q: str = "", limit: int = 20):
    from matchpay.organize import normalize as nz
    from rapidfuzz import fuzz
    qq = nz.clean(q)
    items = list(W.customers.values())
    if qq:
        items.sort(key=lambda c: -max([fuzz.token_set_ratio(qq, nz.clean(t)) for t in [c.name] + c.aliases] + [0]))
    return [{"customer_key": c.customer_key, "name": c.name, "aliases": c.aliases, "ref": c.ref,
             "open_invoices": [dict(invoice_no=i.invoice_no, date=i.date.isoformat(), amount=i.amount / 100,
                                    available=i.residual / 100) for i in W.invoices if i.customer_key == c.customer_key and i.residual > 0]}
            for c in items[:limit]]


class AllocIn(BaseModel):
    invoice_no: str
    amount: float


class DecisionIn(BaseModel):
    action: str                      # approve | reject | change | reopen
    user: str = "comptable"
    customer_key: str | None = None
    allocations: list[AllocIn] | None = None
    note: str = ""


@app.post("/api/lines/{line_id}/decision")
def decide(line_id: str, d: DecisionIn):
    m = W.matches.get(line_id)
    l = next((x for x in W.lines if x.line_id == line_id), None)
    if m is None or l is None:
        raise HTTPException(404, "run the match first")
    before = {"customer_key": m.customer_key, "allocations": [[a.invoice_no, a.amount] for a in m.allocations], "status": m.status}
    if d.action == "approve":
        if not m.customer_key:
            raise HTTPException(400, "nothing to approve: choose a customer first")
        m.status, m.approved_by = "approved", d.user
    elif d.action == "reject":
        m.status, m.approved_by = "rejected", d.user
    elif d.action == "reopen":
        m.status, m.approved_by = "proposed", ""
    elif d.action == "change":
        if not d.customer_key or d.customer_key not in W.customers:
            raise HTTPException(400, "unknown customer")
        allocs = []
        seen_invoices = set()
        for a in d.allocations or []:
            if a.invoice_no in seen_invoices:
                raise HTTPException(400, f"invoice {a.invoice_no} is duplicated in this correction")
            seen_invoices.add(a.invoice_no)
            inv = next((i for i in W.invoices if i.invoice_no == a.invoice_no), None)
            if inv is None or inv.customer_key != d.customer_key:
                raise HTTPException(400, f"invoice {a.invoice_no} does not belong to this customer")
            if inv.date > l.date:
                raise HTTPException(400, f"invoice {a.invoice_no} was issued after the payment date")
            cents = round(a.amount * 100)
            if cents <= 0 or cents > W.available(a.invoice_no, line_id):
                raise HTTPException(400, f"amount on {a.invoice_no} exceeds what is still open")
            allocs.append(Allocation(a.invoice_no, cents))
        if sum(a.amount for a in allocs) > l.amount:
            raise HTTPException(400, "allocations exceed the payment amount")
        m.customer_key, m.allocations = d.customer_key, allocs
        m.method, m.status, m.approved_by = "human", "changed", d.user
        m.reasons = m.reasons + [f"corrigé par {d.user}" + (f": {d.note}" if d.note else "")]
        if sum(a.amount for a in allocs) < l.amount:
            m.flags = sorted(set(m.flags) | {"partially_allocated"})
    else:
        raise HTTPException(400, "unknown action")
    W.store.save_matches([m])
    W.store.audit(d.user, f"decision:{d.action}", line_id, {"before": before, "after": {
        "customer_key": m.customer_key, "allocations": [[a.invoice_no, a.amount] for a in m.allocations], "status": m.status},
        "note": d.note})
    return _line_view(l)


class BulkIn(BaseModel):
    band: str = "confident"
    user: str = "comptable"


@app.post("/api/approve-bulk")
def approve_bulk(b: BulkIn):
    if b.band != "confident":
        raise HTTPException(400, "bulk approval is only allowed for the confident band")
    n = 0
    for m in W.matches.values():
        if m.band == "confident" and m.status == "proposed":
            m.status, m.approved_by = "approved", b.user
            n += 1
    W.store.save_matches(list(W.matches.values()))
    W.store.audit(b.user, "decision:bulk_approve", "confident", {"lines": n})
    return {"approved": n, **summary()}


def _download(data: bytes, name: str, media: str = "text/csv; charset=utf-8"):
    return Response(data, media_type=media, headers={"Content-Disposition": f'attachment; filename="{name}"'})


@app.get("/api/export/{kind}")
def export_file(kind: str, user: str = "comptable"):
    lines_by_id = {l.line_id: l for l in W.lines}
    ms = list(W.matches.values())
    if kind == "odoo_payments.csv":
        data = export.odoo_payments(lines_by_id, ms, W.customers, W.cfg["export"]["journal"])
    elif kind == "matched_statement.csv":
        data = export.matched_statement(W.lines, W.matches, W.customers)
    elif kind == "cheque_reversals.csv":
        data = export.reversal_journal(lines_by_id, ms, W.customers)
    elif kind == "money_ledger.csv":
        data = export.money_ledger(reconcile(W.lines, W.invoices, W.matches), W.customers)
    else:
        raise HTTPException(404, "unknown export")
    W.store.audit(user, "export", kind, {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()[:16]})
    return _download(data, kind)


@app.get("/api/ledger")
def ledger(detail: bool = False):
    """MPA-1 money outputs: statement totals, per-invoice movements and invariant check (docs/algorithm.md)."""
    if not W.matches:
        raise HTTPException(400, "run the match first")
    L = reconcile(W.lines, W.invoices, W.matches)
    cents = lambda v: v / 100  # noqa: E731
    out = {"ok": L.ok, "violations": L.violations,
           "totals": {k: (cents(v) if k not in ("lines", "invoices_touched", "invoices_closed_if_all_approved") else v)
                      for k, v in L.totals.items()}}
    if detail:
        out["invoices"] = [{**asdict(i), **{k: cents(getattr(i, k)) for k in ("residual_before", "committed", "reserved",
                                                                         "reversed", "residual_after", "residual_if_all_approved")}}
                           for i in L.invoices]
    return out


@app.get("/api/audit")
def audit(n: int = 200):
    return W.store.audit_tail(n)


@app.get("/api/quality")
def quality():
    return {"lineage": W.store.lineage_rows(), "warnings": W.meta.get("warnings", []), "checks": W.meta.get("checks", {}),
            "reimport": W.meta.get("reimport", False), "tables": ["dim_customer", "fact_invoice", "fact_bank_line",
                                                                   "fact_payment_match", "meta_lineage", "audit_log"]}


@app.get("/api/results")
def results():
    p = ROOT / "eval" / "results.json"
    if not p.exists():
        raise HTTPException(404, "run `make eval` first")
    r = json.loads(p.read_text())
    slim = {k: {"overall": v["overall"], "no_reference": v["no_reference"], "by_kind": v["by_kind"]} for k, v in r["results"].items()}
    return {"set": r["set"], "thresholds": r["thresholds"], "n": r["n_payment_lines"], "systems": slim}


@app.get("/api/vps/proof")
def vps_proof():
    return build_vps_proof(ROOT)


@app.get("/api/bi/tables")
def bi_tables():
    lineage = W.store.lineage_rows()
    L = reconcile(W.lines, W.invoices, W.matches) if W.matches else None
    pay = [l for l in W.lines if W.matches.get(l.line_id) and W.matches[l.line_id].band not in ("not_customer", "event")]
    confident_n = sum(1 for l in pay if W.matches[l.line_id].band == "confident")
    credits = L.totals["credits"] if L else sum(l.amount for l in W.lines if l.amount > 0)
    unapplied = L.totals["unapplied"] if L else credits
    matched_cents = (L.totals["allocated_committed"] + L.totals["allocated_reserved"]) if L else 0

    inv_open_counts: dict[str, int] = {}
    for inv in W.invoices:
        if inv.residual > 0:
            inv_open_counts[inv.customer_key] = inv_open_counts.get(inv.customer_key, 0) + 1

    fact_payment_match = []
    for l in W.lines[:60]:
        m = W.matches.get(l.line_id)
        if not m:
            continue
        c = W.customers.get(m.customer_key) if m.customer_key else None
        fact_payment_match.append({
            "line_id": l.line_id, "row": l.position + 2, "date": l.date.isoformat(),
            "amount": l.amount / 100, "label": l.label_raw,
            "customer_key": m.customer_key, "customer_name": c.name if c else None,
            "invoices": [a.invoice_no for a in m.allocations],
            "method": m.method, "confidence": m.confidence, "band": m.band,
            "status": m.status, "config_version": m.config_version,
        })

    if L is not None:
        fact_invoice = [
            {
                "invoice_no": i.invoice_no, "customer_key": i.customer_key,
                "customer_name": W.customers[i.customer_key].name if i.customer_key in W.customers else None,
                "residual_before": i.residual_before / 100, "committed": i.committed / 100,
                "reserved": i.reserved / 100, "reversed": i.reversed / 100,
                "residual_after": i.residual_after / 100,
                "status": "soldée" if i.residual_if_all_approved == 0 else ("partielle" if i.reserved + i.committed > 0 else "ouverte"),
            }
            for i in L.invoices[:80]
        ]
    else:
        fact_invoice = [
            {
                "invoice_no": i.invoice_no, "customer_key": i.customer_key,
                "customer_name": W.customers[i.customer_key].name if i.customer_key in W.customers else None,
                "residual_before": i.residual / 100, "committed": 0.0,
                "reserved": 0.0, "reversed": 0.0, "residual_after": i.residual / 100,
                "status": i.status,
            }
            for i in W.invoices[:80]
        ]

    dim_customer = [
        {
            "customer_key": c.customer_key, "name": c.name, "aliases": c.aliases,
            "ref": c.ref, "open_invoices": inv_open_counts.get(c.customer_key, 0),
        }
        for c in list(W.customers.values())[:80]
    ]

    fact_bank_line = [
        {
            "line_id": l.line_id, "row": l.position + 2, "date": l.date.isoformat(),
            "amount": l.amount / 100, "line_type": l.line_type,
            "label": l.label_raw, "label_clean": l.label_clean, "cheque_no": l.cheque_no,
        }
        for l in W.lines[:60]
    ]

    return {
        "loaded": bool(W.lines),
        "ran": bool(W.matches),
        "kpis": {
            "confident_rate": (confident_n / len(pay)) if pay else 0.0,
            "unapplied_ratio": (unapplied / credits) if credits > 0 else 0.0,
            "unapplied_da": unapplied / 100,
            "matched_da": matched_cents / 100,
            "total_credits_da": credits / 100,
            "invoices_touched": L.totals["invoices_touched"] if L else 0,
            "invoices_closed_if_all_approved": L.totals["invoices_closed_if_all_approved"] if L else 0,
            "ledger_ok": L.ok if L else True,
            "violations_count": len(L.violations) if L else 0,
            "lineage_batches": len(lineage),
            "customers_count": len(W.customers),
            "lines_count": len(W.lines),
            "invoices_count": len(W.invoices),
        },
        "tables": {
            "fact_payment_match": fact_payment_match,
            "fact_invoice": fact_invoice,
            "dim_customer": dim_customer,
            "fact_bank_line": fact_bank_line,
            "meta_lineage": lineage,
        },
    }


@app.get("/api/engine/logs")
def engine_logs(n: int = 100):
    L = reconcile(W.lines, W.invoices, W.matches) if W.matches else None
    return {
        "trace": W.meta.get("trace", []),
        "summary": {
            "ran_at": W.meta.get("ran_at"),
            "run_seconds": W.meta.get("run_seconds"),
            "config_version": W.cfg_version,
            "source": W.meta.get("source"),
            "profile": W.meta.get("profile"),
            "ledger_ok": L.ok if L else None,
            "violations": L.violations if L else [],
        },
        "audit": W.store.audit_tail(n),
        "ai_jobs": [],
    }


# ------------------------------------------------------------------------- static web app (SPA)
WEB = ROOT / "web" / "build"
if WEB.exists():
    app.mount("/_app", StaticFiles(directory=WEB / "_app"), name="app-assets")

    @app.get("/{path:path}", include_in_schema=False)
    def spa(path: str):
        if path == "api" or path.startswith("api/"):
            # Unknown API route: JSON 404 like the Rust backend, never the SPA page.
            raise HTTPException(404, "Not Found")
        f = (WEB / path).resolve()
        if path and f.is_file() and WEB in f.parents:
            return FileResponse(f)
        fallback = WEB / "200.html" if (WEB / "200.html").exists() else WEB / "index.html"
        return FileResponse(fallback)
