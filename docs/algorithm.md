# MPA-1 — MatchPay Allocation algorithm (statement ↔ invoices, with money inputs and outputs)

Implementation: `matchpay/extensions/bank_match/` (`rules.py`, `features.py`, `model.py`, `combos.py`, `pipeline.py`, `ledger.py`).
All money is **integer centimes** (`1 DA = 100`). No floats touch money.

## 1. Inputs

| Symbol | Content | Money fields |
|---|---|---|
| **S** | Bank statement lines `s = (id, date, amount, label, cheque_no)` from a bank profile | `amount` signed: credit > 0, debit < 0 |
| **I** | Open invoices `i = (no, customer, date, due, amount, residual)` from the ERP export | `residual` = what is still owed before this statement |
| **C** | Customers `c = (key, legal name, aliases[])`; aliases may be Arabic or trade names | — |
| **P** | Parameters from `config/company_demo.yaml` + model: θ (confident threshold, chosen on set A), margin m = 0.10, p_min = 0.20, k = 12 candidates, max 6 invoices per combination | — |

## 2. Outputs

Per statement line, a **proposal** `(customer, allocations[(invoice, cents)], band, method, confidence, reasons, candidates)`, plus the **money ledger**:

| Level | Output | Definition |
|---|---|---|
| Line | `allocated`, `unapplied` | `allocated = Σ allocations`, `unapplied = amount − allocated ≥ 0` (credits) |
| Invoice | `residual_before`, `committed`, `reserved`, `reversed`, `residual_after`, `residual_if_all_approved` | committed = approved/changed allocations; reserved = proposed allocations (released if rejected); reversed = approved bounced-cheque reversals; `residual_after = residual_before − committed + reversed` |
| Statement | credits, debits, allocated (committed / reserved), unapplied, unmatched, fees, reversals, other debits, net | see invariants |
| Exports | `odoo_payments.csv` (approved allocations), `matched_statement.csv` (every line + decision), `cheque_reversals.csv` (411/512 entries), `money_ledger.csv` (per invoice) | ERP import / audit |

## 3. Algorithm

```
MPA-1(S, I, C, P):
  R ← copy of residuals of I                          # working residual, consumed as we propose
  for s in S:  s.type ← CLASSIFY(s)                   # customer_payment | fee | cheque_rejection | other_debit

  # Pass 1 — exact rule (runs first; the rule wins whenever it applies)
  for s in S where s.type = customer_payment, in date order:
      refs ← invoice numbers in s.label that are open in R, dated ≤ s.date, and all of ONE customer
      if refs ≠ ∅:
          T ← Σ R[r] for r in refs
          if s.amount = T:  propose(s, customer(refs), [(r, R[r])], band=confident, method=rule)
          if s.amount < T:  fill refs in label order;  band=review, flag=partial
          if s.amount > T:  allocate T, unapplied = s.amount − T; band=review, flag=overpayment
          R ← R − allocations

  # Pass 2 — which customer? (local model; no external call)
  for s in remaining customer payments:
      K ← top-k candidates by token-set similarity on clean names AND on consonant skeletons (Arabic ↔ Latin)
      for c in K:  x(s,c) ← features: name similarities, coverage, truncation, initials, alias,
                                       lead over next name, amount fit (single / combination / partial) in R
                   p(s,c) ← Platt-calibrated logistic regression
      (c1,p1), (c2,p2) ← best two
      if p1 < p_min:                      → unmatched (abstain), unapplied = s.amount
      confident_customer ← p1 ≥ θ and p1 − p2 ≥ m

  # Pass 3 — which invoices? (search ONLY inside c1's open invoices dated ≤ s.date)
  process lines: confident customers first, then by p1 descending, then by date
      O ← { i ∈ I : customer(i) = c1, R[i] > 0, date(i) ≤ s.date }
      if exactly one i ∈ O with R[i] = s.amount:      single   (unique)
      elif several i with R[i] = s.amount:            single_fifo (oldest due; not unique → review)
      else Q ← SUBSET-SUM(O, s.amount, max 6, limit 2)  # integer centimes, bounded DFS with suffix pruning
           |Q| = 1 → grouped (unique);  |Q| ≥ 2 → grouped, several combinations → review
      elif s.amount > Σ R[O]:                        overpayment: allocate all of O, unapplied = excess → review
      else:                                          partial: oldest due invoice with R > amount → review
      band ← confident  iff confident_customer and allocation unique and kind ∈ {single, grouped}
             review     otherwise
      R ← R − allocations                            # reservation: two proposals can never spend the same residual

  # Bounced Cheque Guard (same modules, second chain)
  for s with type = cheque_rejection:
      d ← the earlier credit with the same cheque number
      propose reversal: allocations = −(allocations of d); band=event; re-open invoices; credit-hold proposal

  # Not customer money
  fees / other debits → band=not_customer

  LEDGER ← RECONCILE(S, I, proposals)               # money outputs + invariant check (§4)
  return proposals, LEDGER
```

**Human step (pilot):** every proposal starts as `proposed`. The accountant approves (bulk only in the confident band), changes the customer and allocations (validated against what is still available), or rejects (the money stays unapplied). Each decision is logged with user, time, before/after, and config version. Nothing is written into the ERP; the export is imported by the accountant.

**Complexity:** with |S| lines, |C| customers and at most n open invoices per customer, the run costs O(|S|·k) feature computations. Subset-sum is bounded by `max_nodes = 200 000` per line and in practice explores a few hundred nodes (≤ 15 invoices per customer, ≤ 6 per combination, sorted with suffix-sum pruning). About 1 s for 415 lines on a laptop CPU.

## 4. Money invariants (checked by `ledger.reconcile`, enforced in tests on every dataset)

| ID | Invariant |
|---|---|
| I1 | For every credit: `allocated ≤ amount` and `unapplied = amount − allocated` |
| I2 | For every invoice: `committed + reserved ≤ residual_before` (no invoice is paid twice) |
| I3 | Every allocation is a positive integer number of centimes on credits (negative only on approved reversals) |
| I4 | Statement conservation: `credits = allocated_committed + allocated_reserved + unapplied` and `debits = fees + reversals + other_debits` |
| I5 | Allocations only go to invoices of the proposed customer |
| I6 | A proposal never pays an invoice issued after the payment date |

I6 was added on 4 Dec after the ledger caught proposals paying future invoices. The generator had the same flaw, which led to test design v2 (decision D-12).

## 5. Worked example (illustrative numbers, synthetic customer)

Open invoices of customer **C014 SARL BENALI MOHAMED**: `2026-0101` 120 000,00 · `2026-0145` 245 000,00 · `2026-0190` 80 500,00 DA.

| Statement line | Pass | Result | Money out |
|---|---|---|---|
| `VIR RECU ETS BENALI MED` 245 000,00 | 2 → p1 = 0.93 (C014), p2 = 0.04; 3 → exactly one invoice at 245 000,00 | confident, single | `2026-0145` −245 000,00 · unapplied 0 |
| `VIREMENT بن علي محمد` 200 500,00 | 2 → C014 via the consonant skeleton; 3 → 120 000,00 + 80 500,00 is the unique combination | confident, grouped | `2026-0101` −120 000,00, `2026-0190` −80 500,00 · unapplied 0 |
| `VERSEMENT BENALI M` 50 000,00 | 2 → C014 0.55 vs C015 BENALI MOHAND 0.51: margin < 0.10 | review | proposal only; residuals reserved until the accountant decides |
| `REJET CHQ N 1234567` −245 000,00 | Guard: linked to the cheque deposit | event | after approval: `2026-0145` re-opened +245 000,00; credit hold proposed |

## 6. What is measured (and where)

* Customer precision and coverage of the confident band, per line kind and per name-variant family, against three baselines that share every step except "which customer": `eval/results.md`.
* Money invariants on all four datasets: `tests/test_matchpay.py::test_money_invariants_hold_on_every_dataset`.
* Not measured yet: DA left unapplied and wrong chases avoided on real customer data (pilot metric).
