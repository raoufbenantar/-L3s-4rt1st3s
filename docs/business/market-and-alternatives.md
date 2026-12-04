# B3 — Market size (bottom-up) and alternatives

Labels: **SOURCED** (public source named in the plan), **SCENARIO** (our assumption on a sourced input), **HYPOTHESIS** (to test in conversations).

## Bottom-up size

| Input | Value | Label |
|---|---|---|
| Wholesale activity registrations (CNRC, Dec 2025, via TSA) | 115,423 — registrations, **not** distinct firms | SOURCED |
| Legal-entity share | 11.3% economy-wide (low) · 25–30% production-sector stand-in (high) | SOURCED inputs, share is a SCENARIO |
| Target firms (legal-entity wholesalers) | ≈ 13,000 (low) · ≈ 29,000–35,000 (high) | SCENARIO |
| Serviceable (has an accountant + material bank flows) | 25% | HYPOTHESIS |
| Average price | ≈ 150,000 DA / year (mix of Starter ~120k and Business ~180k) | HYPOTHESIS |
| **SAM** | **≈ 0.49 B DA / yr (low: 13,000 × 25% × 150k)** · ≈ 1.1–1.3 B DA / yr (high) | SCENARIO |
| First market, 3 years (SOM) | 100 customers ≈ 15 M DA / yr | Target |

Show the **low case** on the slide. Never "1% of a huge market". Fix applied: the previous draft used 360k DA/yr, which contradicted the 10–15k DA/month price.

## Alternatives

| Alternative | What it does | Gap | Reason to switch |
|---|---|---|---|
| Excel + accountant | Manual matching by amount and name | Hours, errors, no audit trail | Time, fewer wrong chases, traceable decisions |
| Odoo built-in reconciliation | Rule matching on reference/amount (SOURCED, Odoo docs) | No documented fuzzy or Arabic/Latin name matching | Proposes a customer when the label has no reference — **to demonstrate on a test Odoo before saying it on stage** |
| Odoo third-party add-ons | Fuzzy/AI matching, USD 45–172 (SOURCED) | Odoo only, not Algeria-specific | Works with Sage, local ERPs and Excel; runs on site |
| Sage 100 / X3 | Statement import, bank reconciliation (SOURCED) | French bank formats, rule-based | Same |
| Local ERPs (GeniSoft, Facturili, …) | Invoicing, some reconciliation | No matching engine found in public sources | Add-on, not a replacement |
| Do nothing | — | Unapplied cash, disputes | — |

Wording: "no reconciliation-first product found in public sources" — never "no competitors".
