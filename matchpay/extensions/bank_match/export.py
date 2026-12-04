"""Exports of APPROVED decisions only. Nothing is written into an ERP: the accountant imports the file.

The Odoo column layout is a starting point. Decision F4: the free test must end with the file
imported into the buyer's own ERP, so ask each buyer for their import template and add a profile.
"""
from __future__ import annotations

import csv
import io

from matchpay.schema import DimCustomer, FactBankLine, FactPaymentMatch


def _csv(rows: list[list], header: list[str], delimiter: str = ",") -> bytes:
    buf = io.StringIO()
    w = csv.writer(buf, delimiter=delimiter)
    w.writerow(header)
    w.writerows(rows)
    return ("﻿" + buf.getvalue()).encode("utf-8")   # BOM so Excel opens Arabic correctly


def odoo_payments(lines: dict[str, FactBankLine], matches: list[FactPaymentMatch], customers: dict[str, DimCustomer],
                  journal: str = "BANQUE") -> bytes:
    """One row per (payment, invoice) allocation; Odoo-style column names (verify against the buyer's template)."""
    rows = []
    for m in matches:
        if m.status not in ("approved", "changed") or not m.customer_key or m.band == "event":
            continue
        l = lines[m.line_id]
        c = customers.get(m.customer_key)
        for a in m.allocations:
            rows.append([l.date.isoformat(), c.name if c else m.customer_key, c.ref if c else "", f"{a.amount / 100:.2f}",
                         journal, "inbound", a.invoice_no, f"{l.label_raw} [{l.line_id}]"])
    return _csv(rows, ["date", "partner_id", "partner_ref", "amount", "journal_id", "payment_type", "invoice_ref", "memo"])


def matched_statement(lines: list[FactBankLine], by_line: dict[str, FactPaymentMatch], customers: dict[str, DimCustomer]) -> bytes:
    """The whole statement with the decision next to each line (for Excel users and the audit file)."""
    rows = []
    for l in lines:
        m = by_line.get(l.line_id)
        c = customers.get(m.customer_key) if m and m.customer_key else None
        rows.append([l.date.isoformat(), l.label_raw, f"{l.amount / 100:.2f}", l.line_type,
                     m.band if m else "", m.status if m else "", c.name if c else "",
                     " + ".join(f"{a.invoice_no}:{a.amount / 100:.2f}" for a in (m.allocations if m else [])),
                     m.method if m and m.method else "", f"{m.confidence:.2f}" if m else "", m.approved_by if m else "",
                     m.config_version if m else "", l.source_file, l.position + 2])
    return _csv(rows, ["date", "label", "amount", "line_type", "band", "status", "customer", "allocations",
                       "method", "confidence", "approved_by", "config_version", "source_file", "source_row"])


def reversal_journal(lines: dict[str, FactBankLine], matches: list[FactPaymentMatch], customers: dict[str, DimCustomer]) -> bytes:
    """Bounced Cheque Guard: approved reversal proposals as journal lines (debit receivable, credit bank)."""
    rows = []
    for m in matches:
        if m.band != "event" or m.status != "approved" or not m.customer_key:
            continue
        l = lines[m.line_id]
        c = customers.get(m.customer_key)
        amt = abs(l.amount) / 100
        ref = f"REJET CHQ {l.cheque_no}"
        rows.append([l.date.isoformat(), "411 Clients", c.name if c else m.customer_key, f"{amt:.2f}", "", ref])
        rows.append([l.date.isoformat(), "512 Banque", "", "", f"{amt:.2f}", ref])
    return _csv(rows, ["date", "account", "partner", "debit", "credit", "ref"])


def money_ledger(ledger, customers: dict[str, DimCustomer]) -> bytes:
    """MPA-1 per-invoice money movements: what each invoice owed, what was committed/reserved/reversed, what remains."""
    rows = []
    for i in sorted(ledger.invoices, key=lambda x: x.invoice_no):
        c = customers.get(i.customer_key)
        rows.append([i.invoice_no, i.customer_key, c.name if c else "", *(f"{v / 100:.2f}" for v in (
            i.residual_before, i.committed, i.reserved, i.reversed, i.residual_after, i.residual_if_all_approved))])
    t = ledger.totals
    rows.append([])
    rows.append(["TOTALS", "", "credits", f"{t['credits'] / 100:.2f}", "allocated_committed", f"{t['allocated_committed'] / 100:.2f}",
                 "allocated_reserved", f"{t['allocated_reserved'] / 100:.2f}", "unapplied", f"{t['unapplied'] / 100:.2f}"])
    rows.append(["INVARIANTS", "", "OK" if ledger.ok else "; ".join(ledger.violations[:5])])
    return _csv(rows, ["invoice_no", "customer_key", "customer", "residual_before", "committed", "reserved", "reversed",
                       "residual_after", "residual_if_all_approved"])
