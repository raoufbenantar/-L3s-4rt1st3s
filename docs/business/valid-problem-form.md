# Valid Problem Form — draft (edit with real answers before 06:00)

Bracketed items **[…]** can only come from conversations. Do not submit numbers that no buyer gave.

1. **Problem.** Algerian B2B wholesalers cannot quickly tell which customer and which invoice each bank payment covers, because transfer and cheque labels rarely carry an invoice number and names are spelled differently (Latin/Arabic, abbreviations, truncation). Payments stay unapplied, paid customers get chased or blocked, and month-end matching takes [X hours, from interviews].
2. **Buyer.** Finance manager / owner of a wholesaler (legal entity: SARL, EURL, SPA).
3. **Payer.** Same person, from the accounting-tools budget.
4. **Recurring workflow.** Daily/weekly statement review and month-end matching in Excel or the ERP, done by the accountant.
5. **Current workaround.** Manual search by amount and name, phone calls to customers, rule matching in Odoo where available.
6. **Measured cost.** [From conversations only: hours per month-end, DA unapplied, number of wrongly chased/blocked customers last month.]
7. **One measurable result (decision → baseline → recommendation → money).**
   *Decision:* which customer and invoice a payment closes, and therefore whom to chase or keep on credit hold.
   *Baseline:* the accountant's current method (exact reference, then amount).
   *Recommendation:* a proposed match with calibrated confidence and evidence; a human approves.
   *Money:* DA of payments left unapplied, plus paid customers wrongly chased or blocked at month-end, measured with the buyer during the free test.
   *Model metric reported alongside:* share of lines correctly proposed on a held-out labelled set vs three baselines (synthetic so far: `eval/results.md`).
8. **Legal feasibility.** Synthetic data in the prototype. The product runs on the customer's server, read-only, with human approval. Law 18-07 (as amended) items are listed as *to verify* (see `lean-stack-legal-map.md`).
9. **Expansion step.** Bounced Cheque Guard (already in the prototype as a second pipeline), then Short-Pay Resolver, for the same buyer.

Evidence attached: conversation log (N = [ ]), outreach screenshot(s), [shared sample: yes/no, with written consent].
