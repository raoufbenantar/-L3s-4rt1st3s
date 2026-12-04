"""L2/L5 rules: line type and invoice-reference matching. Rules first: they are exact and explainable."""
from __future__ import annotations

import re
from dataclasses import dataclass, field

from matchpay.organize import normalize as nz
from matchpay.schema import Allocation, FactBankLine, FactInvoice

_FEE = re.compile(r"\b(FRAIS|COMMISSION|COMM|AGIOS|TENUE DE COMPTE|TIMBRE|TVA SUR FRAIS)\b", re.I)
_REJECT = re.compile(r"\b(REJET|IMPAYE|RETOUR)\b.*\b(CHQ|CHEQUE)\b|\b(CHQ|CHEQUE)\b.*\b(REJET|IMPAYE|RETOUR)\b", re.I)


def _da(centimes: int) -> str:
    return f"{centimes / 100:,.2f} DA".replace(",", " ")


def classify_line(line: FactBankLine) -> str:
    """Closed set: customer_payment | fee | cheque_rejection | other_debit."""
    if line.amount < 0:
        if _REJECT.search(line.label_raw):
            return "cheque_rejection"
        if _FEE.search(line.label_raw):
            return "fee"
        return "other_debit"
    if line.amount > 0:
        return "customer_payment"
    return "unknown"


@dataclass
class RuleMatch:
    customer_key: str
    allocations: list[Allocation]
    reasons: list[str] = field(default_factory=list)
    flags: list[str] = field(default_factory=list)
    exact: bool = True


def reference_match(line: FactBankLine, open_by_no: dict[str, FactInvoice]) -> RuleMatch | None:
    """Invoice number(s) in the label that exist among open invoices of ONE customer."""
    refs = [r for r in dict.fromkeys(nz.extract_invoice_refs(line.label_raw))
            if r in open_by_no and open_by_no[r].date <= line.date]   # MPA-1 I6: never pay a future invoice
    if not refs:
        return None
    invs = [open_by_no[r] for r in refs]
    customers = {i.customer_key for i in invs}
    if len(customers) != 1:
        return None
    ck = customers.pop()
    total = sum(i.residual for i in invs)
    reasons = [f"n° de facture {', '.join(refs)} trouvé dans le libellé"]
    if line.amount == total:
        return RuleMatch(ck, [Allocation(i.invoice_no, i.residual) for i in invs], reasons + ["montant égal au solde ouvert"])
    if line.amount < total:
        # partial: fill invoices in label order
        left, allocs = line.amount, []
        for i in invs:
            a = min(left, i.residual)
            if a > 0:
                allocs.append(Allocation(i.invoice_no, a))
            left -= a
        return RuleMatch(ck, allocs, reasons + [f"paie {_da(line.amount)} sur {_da(total)} ouverts"],
                         flags=["partial"], exact=False)
    return RuleMatch(ck, [Allocation(i.invoice_no, i.residual) for i in invs],
                     reasons + [f"montant supérieur de {_da(line.amount - total)} aux factures citées"],
                     flags=["overpayment"], exact=False)
