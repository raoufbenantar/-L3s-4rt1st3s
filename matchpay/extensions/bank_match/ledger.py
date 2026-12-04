"""MPA-1 money ledger: the money inputs and outputs of the matching algorithm (spec: docs/algorithm.md).

Inputs  : statement lines (signed integer centimes), open invoices (residual in centimes), proposals.
Outputs : per line   -> allocated + unapplied (= amount, always)
          per invoice -> residual_before, committed (approved), reserved (proposed), residual_after
          statement   -> credits = allocated + unapplied ; debits = fees + reversals + other
          invariants  -> list of violations (must be empty)

Status semantics: `approved`/`changed` allocations are COMMITTED; `proposed` allocations are RESERVED
(they hold the residual so two proposals cannot spend the same invoice, and are released when the
accountant rejects or changes the line); `rejected` allocations hold nothing.
"""
from __future__ import annotations

from dataclasses import asdict, dataclass, field

from matchpay.schema import FactBankLine, FactInvoice, FactPaymentMatch

COMMITTED = ("approved", "changed")


@dataclass
class LineMoney:
    line_id: str
    date: str
    amount: int            # centimes, signed
    kind: str              # credit_matched | credit_unmatched | fee | reversal | other_debit
    customer_key: str | None
    allocated: int         # centimes put on invoices (credits) or reversed (bounces, negative)
    unapplied: int         # credits only: amount - allocated (>= 0)
    status: str
    band: str


@dataclass
class InvoiceMoney:
    invoice_no: str
    customer_key: str
    residual_before: int
    committed: int         # approved allocations
    reserved: int          # proposed allocations (released if rejected)
    reversed: int          # approved bounced-cheque reversals re-opening this invoice
    residual_after: int    # residual_before - committed + reversed (what the ERP shows after import)
    residual_if_all_approved: int


@dataclass
class Ledger:
    lines: list[LineMoney]
    invoices: list[InvoiceMoney]
    totals: dict
    violations: list[str] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return not self.violations

    def to_dict(self) -> dict:
        return {"ok": self.ok, "totals": self.totals, "violations": self.violations,
                "lines": [asdict(l) for l in self.lines], "invoices": [asdict(i) for i in self.invoices]}


def reconcile(lines: list[FactBankLine], invoices: list[FactInvoice], matches: list[FactPaymentMatch] | dict) -> Ledger:
    by_line = matches if isinstance(matches, dict) else {m.line_id: m for m in matches}
    inv = {i.invoice_no: i for i in invoices}
    committed: dict[str, int] = {}
    reserved: dict[str, int] = {}
    reversed_: dict[str, int] = {}
    violations: list[str] = []
    out_lines: list[LineMoney] = []
    t = dict(credits=0, debits=0, allocated_committed=0, allocated_reserved=0, unapplied=0, unapplied_unmatched=0,
             fees=0, reversals=0, other_debits=0, lines=len(lines))

    for l in lines:
        m = by_line.get(l.line_id)
        status = m.status if m else "none"
        band = m.band if m else "none"
        allocs = m.allocations if m else []
        if any(not isinstance(a.amount, int) for a in allocs):
            violations.append(f"I3 {l.line_id}: allocation is not integer centimes")
        if l.amount > 0:
            t["credits"] += l.amount
            live = [] if status == "rejected" else allocs
            alloc = sum(a.amount for a in live)
            if any(a.amount <= 0 for a in live):
                violations.append(f"I3 {l.line_id}: non-positive allocation on a credit")
            if alloc > l.amount:
                violations.append(f"I1 {l.line_id}: allocated {alloc} > amount {l.amount}")
            for a in live:
                i = inv.get(a.invoice_no)
                if i is None:
                    violations.append(f"I5 {l.line_id}: unknown invoice {a.invoice_no}")
                    continue
                if m and m.customer_key and i.customer_key != m.customer_key:
                    violations.append(f"I5 {l.line_id}: invoice {a.invoice_no} belongs to {i.customer_key}, not {m.customer_key}")
                if i.date > l.date and status not in COMMITTED:
                    violations.append(f"I6 {l.line_id}: invoice {a.invoice_no} dated after the payment")
                bucket = committed if status in COMMITTED else reserved
                bucket[a.invoice_no] = bucket.get(a.invoice_no, 0) + a.amount
            unapplied = l.amount - alloc
            t["unapplied"] += max(0, unapplied)
            if status in COMMITTED:
                t["allocated_committed"] += alloc
            else:
                t["allocated_reserved"] += alloc
            kind = "credit_matched" if live and m and m.customer_key else "credit_unmatched"
            if kind == "credit_unmatched":
                t["unapplied_unmatched"] += l.amount
            out_lines.append(LineMoney(l.line_id, l.date.isoformat(), l.amount, kind, m.customer_key if m else None,
                                       alloc, unapplied, status, band))
        else:
            t["debits"] += -l.amount
            if band == "event":
                kind = "reversal"
                t["reversals"] += -l.amount
                if status in COMMITTED:
                    for a in allocs:   # negative allocations re-open invoices
                        reversed_[a.invoice_no] = reversed_.get(a.invoice_no, 0) - a.amount
            elif l.line_type == "fee":
                kind = "fee"
                t["fees"] += -l.amount
            else:
                kind = "other_debit"
                t["other_debits"] += -l.amount
            out_lines.append(LineMoney(l.line_id, l.date.isoformat(), l.amount, kind, m.customer_key if m else None,
                                       sum(a.amount for a in allocs), 0, status, band))

    out_inv = []
    for i in invoices:
        c, r, rv = committed.get(i.invoice_no, 0), reserved.get(i.invoice_no, 0), reversed_.get(i.invoice_no, 0)
        if c + r > i.residual:
            violations.append(f"I2 {i.invoice_no}: committed {c} + reserved {r} exceed residual {i.residual}")
        if c or r or rv:
            out_inv.append(InvoiceMoney(i.invoice_no, i.customer_key, i.residual, c, r, rv,
                                        i.residual - c + rv, i.residual - c - r + rv))
    # I4: statement conservation
    if t["credits"] != t["allocated_committed"] + t["allocated_reserved"] + t["unapplied"]:
        violations.append("I4 credits != allocated + unapplied")
    if t["debits"] != t["fees"] + t["reversals"] + t["other_debits"]:
        violations.append("I4 debits != fees + reversals + other debits")
    t["net"] = t["credits"] - t["debits"]
    t["invoices_touched"] = len(out_inv)
    t["invoices_closed_if_all_approved"] = sum(1 for x in out_inv if x.residual_if_all_approved == 0)
    return Ledger(out_lines, out_inv, t, violations)
