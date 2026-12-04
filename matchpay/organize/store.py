"""SQLite store of the canonical star schema (plan §0ter). BI tools (Power BI, Metabase, Excel)
can read these tables directly. Audit log is append-only.
"""
from __future__ import annotations

import json
import sqlite3
import time
from pathlib import Path

from matchpay.schema import DimCustomer, FactBankLine, FactInvoice, FactPaymentMatch

SCHEMA = """
CREATE TABLE IF NOT EXISTS dim_customer (customer_key TEXT PRIMARY KEY, name TEXT, aliases TEXT, ref TEXT, segment TEXT);
CREATE TABLE IF NOT EXISTS fact_invoice (invoice_no TEXT PRIMARY KEY, customer_key TEXT, date TEXT, due_date TEXT,
    amount_centimes INTEGER, residual_centimes INTEGER, status TEXT);
CREATE TABLE IF NOT EXISTS fact_bank_line (line_id TEXT PRIMARY KEY, date TEXT, amount_centimes INTEGER, bank TEXT,
    label_raw TEXT, label_clean TEXT, line_type TEXT, reference TEXT, cheque_no TEXT, source_file TEXT, source_row INTEGER,
    import_batch TEXT, quality_score REAL);
CREATE TABLE IF NOT EXISTS fact_payment_match (line_id TEXT PRIMARY KEY, customer_key TEXT, allocations TEXT,
    method TEXT, confidence REAL, band TEXT, status TEXT, approved_by TEXT, approved_at TEXT, config_version TEXT,
    reasons TEXT, flags TEXT);
CREATE TABLE IF NOT EXISTS meta_lineage (import_batch TEXT PRIMARY KEY, kind TEXT, source TEXT, file_hash TEXT,
    profile TEXT, records INTEGER, imported_at TEXT, checks TEXT);
CREATE TABLE IF NOT EXISTS audit_log (id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT, actor TEXT, action TEXT,
    object TEXT, detail TEXT);
"""


class Store:
    def __init__(self, path: Path):
        path.parent.mkdir(parents=True, exist_ok=True)
        self.db = sqlite3.connect(path, check_same_thread=False)
        self.db.executescript(SCHEMA)

    def reset(self) -> None:
        for t in ("dim_customer", "fact_invoice", "fact_bank_line", "fact_payment_match", "meta_lineage"):
            self.db.execute(f"DELETE FROM {t}")
        self.db.commit()

    def save_master(self, customers: list[DimCustomer], invoices: list[FactInvoice]) -> None:
        self.db.executemany("INSERT OR REPLACE INTO dim_customer VALUES (?,?,?,?,?)",
                            [(c.customer_key, c.name, "|".join(c.aliases), c.ref, c.segment) for c in customers])
        self.db.executemany("INSERT OR REPLACE INTO fact_invoice VALUES (?,?,?,?,?,?,?)",
                            [(i.invoice_no, i.customer_key, i.date.isoformat(), i.due_date.isoformat(), i.amount,
                              i.residual, i.status) for i in invoices])
        self.db.commit()

    def save_lines(self, lines: list[FactBankLine], batch: str) -> None:
        self.db.executemany("INSERT OR REPLACE INTO fact_bank_line VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)",
                            [(l.line_id, l.date.isoformat(), l.amount, l.bank, l.label_raw, l.label_clean, l.line_type,
                              l.reference, l.cheque_no, l.source_file, l.position + 2, batch, l.quality_score) for l in lines])
        self.db.commit()

    def save_matches(self, matches: list[FactPaymentMatch]) -> None:
        self.db.executemany("INSERT OR REPLACE INTO fact_payment_match VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
                            [(m.line_id, m.customer_key, json.dumps([[a.invoice_no, a.amount] for a in m.allocations]),
                              m.method, m.confidence, m.band, m.status, m.approved_by,
                              time.strftime("%Y-%m-%dT%H:%M:%S") if m.approved_by else None, m.config_version,
                              json.dumps(m.reasons, ensure_ascii=False), json.dumps(m.flags)) for m in matches])
        self.db.commit()

    def lineage(self, batch: str, kind: str, source: str, file_hash: str, profile: str, records: int, checks: dict) -> None:
        self.db.execute("INSERT OR REPLACE INTO meta_lineage VALUES (?,?,?,?,?,?,?,?)",
                        (batch, kind, source, file_hash, profile, records, time.strftime("%Y-%m-%dT%H:%M:%S"),
                         json.dumps(checks, ensure_ascii=False)))
        self.db.commit()

    def audit(self, actor: str, action: str, obj: str, detail: dict) -> None:
        self.db.execute("INSERT INTO audit_log (at, actor, action, object, detail) VALUES (?,?,?,?,?)",
                        (time.strftime("%Y-%m-%dT%H:%M:%S"), actor, action, obj, json.dumps(detail, ensure_ascii=False)))
        self.db.commit()

    def audit_tail(self, n: int = 200) -> list[dict]:
        cur = self.db.execute("SELECT at, actor, action, object, detail FROM audit_log ORDER BY id DESC LIMIT ?", (n,))
        return [dict(at=a, actor=b, action=c, object=d, detail=json.loads(e)) for a, b, c, d, e in cur.fetchall()]

    def lineage_rows(self) -> list[dict]:
        cur = self.db.execute("SELECT import_batch, kind, source, file_hash, profile, records, imported_at, checks FROM meta_lineage ORDER BY imported_at")
        return [dict(batch=a, kind=b, source=c, file_hash=d, profile=e, records=f, imported_at=g, checks=json.loads(h))
                for a, b, c, d, e, f, g, h in cur.fetchall()]
