"""Invoice allocation INSIDE one customer's open invoices (plan §19.3: customer first, then combinations).

Integer centimes only. Bounded search: at most `max_invoices` per combination and only
invoices dated on or before the payment. Returns up to `limit` solutions so the caller can
tell "unique" from "several valid combinations" (-> human review).
"""
from __future__ import annotations

from dataclasses import dataclass
from datetime import date

from matchpay.schema import Allocation, FactInvoice


def _da(centimes: int) -> str:
    return f"{centimes / 100:,.2f} DA".replace(",", " ")


@dataclass
class AllocationProposal:
    allocations: list[Allocation]
    kind: str            # single | single_fifo | grouped | partial | overpayment | none
    unique: bool
    note: str


def subset_sums(invoices: list[FactInvoice], target: int, max_invoices: int = 6, limit: int = 2,
                max_nodes: int = 200_000) -> list[list[FactInvoice]]:
    items = sorted((i for i in invoices if 0 < i.residual <= target), key=lambda i: -i.residual)
    suffix = [0] * (len(items) + 1)
    for k in range(len(items) - 1, -1, -1):
        suffix[k] = suffix[k + 1] + items[k].residual
    out: list[list[FactInvoice]] = []
    nodes = 0

    def dfs(start: int, remaining: int, chosen: list[FactInvoice]) -> None:
        nonlocal nodes
        nodes += 1
        if len(out) >= limit or nodes > max_nodes:
            return
        if remaining == 0 and len(chosen) >= 2:
            out.append(list(chosen))
            return
        if len(chosen) >= max_invoices or start >= len(items) or suffix[start] < remaining:
            return
        for k in range(start, len(items)):
            r = items[k].residual
            if r > remaining:
                continue
            chosen.append(items[k])
            dfs(k + 1, remaining - r, chosen)
            chosen.pop()
            if len(out) >= limit:
                return

    dfs(0, target, [])
    return out


def allocate(amount: int, invoices: list[FactInvoice], pay_date: date | None = None,
             max_invoices: int = 6) -> AllocationProposal:
    opn = [i for i in invoices if i.residual > 0 and (pay_date is None or i.date <= pay_date)]
    if not opn:
        return AllocationProposal([], "none", False, "aucune facture ouverte de ce client avant cette date")
    exact = sorted([i for i in opn if i.residual == amount], key=lambda i: (i.due_date, i.invoice_no))
    if len(exact) == 1:
        i = exact[0]
        return AllocationProposal([Allocation(i.invoice_no, amount)], "single", True, f"montant égal à la facture {i.invoice_no}")
    if len(exact) > 1:
        i = exact[0]
        return AllocationProposal([Allocation(i.invoice_no, amount)], "single_fifo", False,
                                  f"{len(exact)} factures ont ce montant exact ; la plus ancienne échéance est proposée")
    sols = subset_sums(opn, amount, max_invoices=max_invoices)
    if len(sols) == 1:
        s = sorted(sols[0], key=lambda i: i.invoice_no)
        return AllocationProposal([Allocation(i.invoice_no, i.residual) for i in s], "grouped", True,
                                  f"{len(s)} factures font exactement ce montant")
    if len(sols) > 1:
        s = sorted(sols[0], key=lambda i: i.invoice_no)
        return AllocationProposal([Allocation(i.invoice_no, i.residual) for i in s], "grouped", False,
                                  "plusieurs combinaisons de factures possibles ; la première est affichée")
    total = sum(i.residual for i in opn)
    if amount > total:
        return AllocationProposal([Allocation(i.invoice_no, i.residual) for i in opn], "overpayment", False,
                                  f"montant supérieur de {_da(amount - total)} à toutes les factures ouvertes")
    bigger = sorted([i for i in opn if i.residual > amount], key=lambda i: (i.due_date, i.invoice_no))
    if bigger:
        i = bigger[0]
        return AllocationProposal([Allocation(i.invoice_no, amount)], "partial", False,
                                  f"paiement partiel : {_da(amount)} sur {_da(i.residual)}, imputé à la plus ancienne échéance")
    # pay oldest invoices first, last one partially
    left, allocs = amount, []
    for i in sorted(opn, key=lambda i: (i.due_date, i.invoice_no)):
        a = min(left, i.residual)
        allocs.append(Allocation(i.invoice_no, a))
        left -= a
        if left == 0:
            break
    return AllocationProposal(allocs, "partial", False, "aucune combinaison exacte ; factures les plus anciennes servies d'abord")
