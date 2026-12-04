# Pitch (5 minutes) · demo script · Q&A · risks

Integrity filter for every slide (plan "never say"): no "the only…", no "AI wins", no "more accurate than accountants", no "99% precision" as a fact, no "removes legal problems", no "autonomous agent", no claims about Odoo that were not tested, no unbuilt part shown as built, no friends counted as conversations.

## Deck (13 slides, three-pillar logic, identity v2) — https://claude.ai/artifact/ViQF3sXhAYUKcMAaqnSE4s

| # | Slide | Content |
|---|---|---|
| 1 | Cover | « Chaque virement, son client. » + the platform sentence: clean financial data layer, sold as decisions, one extension at a time |
| 2 | Hook | A SYNTHETIC label: who paid, which invoice? Data scattered across the bank PDF, the ERP and Excel |
| 3 | Problem | [Buyer quote, hours, DA from conversations] |
| 4 | Evidence | [N conversations, payment mix, sample shared, one change made] |
| 5 | **Three pillars** | Collect → Organize → Serve; the logo reads the same way |
| 6 | Pillar 1 · Collect | Built: file connectors, 2 bank profiles, import checks. Next: Odoo, PDF, a source-proposing assistant (admin approves) |
| 7 | Pillar 2 · Organize | Canonical tables, Latin/Arabic names unified, money equation checked on every run |
| 8 | Pillar 3 · Serve | Bank Match (rule → model → invoice search → human) + Bounced Cheque Guard; the next extensions |
| 9 | Live demo | The three pillars on 415 synthetic lines |
| 10 | Model vs rules | Results table (synthetic), set C, limits |
| 11 | Offer & model | Platform + 1 extension subscription; extensions as add-ons; free test and pilot |
| 12 | Market | Low case ≈ 0.49 B DA/yr; alternatives |
| 13 | GTM & risks | Two channels, first 10, [real action], tests already planned; slogan |

## Demo script (2 minutes, rehearsed; backup: `docs/brand/promo/matchpay-app-walkthrough.mp4`)

The app carries this script: **Vue d’ensemble → Démo guidée** opens a presenter panel (9 steps, the line to say, and a « Montrer » button that jumps to the exact line). It works on both backends. Business logic of the order: the judge first sees the **decision in dinars** (who paid, who to block, what to clarify), then **why** it is trustworthy (evidence, abstention, human approval), then the **proof on this very statement**.

1. (0:00) "A month of statement lines from a synthetic wholesaler: 415 lines, 400 customer payments." Guide step 1 loads and matches.
2. (0:15) **Ce que ce relevé change** (finance manager view): 79 customers paid → 455 invoices leave the chase list once validated; 3 customers to put on credit hold (bounced cheques, named); 53 partial payments → chase the remainder, not the invoice; 16.3 M DA to clarify. "Everything is a proposal until the accountant validates it."
3. (0:35) **Vérifier** → open a line with an Arabic label → evidence card: recognised form, probability, the reasons ▲/▼.
4. (0:55) Open a grouped payment: three invoices summing exactly to the amount, inside that customer only.
5. (1:10) In the **À vérifier** tab, open an ambiguous line (surname + initial only: `VIREMENT DE GUERFI S` — SARL GUERFI SALIM or EURL GUERFI SALAH?): the system abstains → **Corriger**, pick the customer and the invoices; the total check turns green; save → logged.
6. (1:30) **Chèques rejetés**: the rejection linked to its deposit; proposal to re-open the invoices and put the customer on hold.
7. (1:40) **Confiants** → "Valider les N confiants" (each approval logged by name) → **Exporter** → open `odoo_payments.csv` in Excel.
8. (1:55) **Sur ce relevé : la règle seule contre MatchPay** (guide step 9): the invoice-number rule alone settles 120 lines (79.3 M DA, 21 %); MatchPay proposes 392 (372.7 M DA, 97 %); 309 of 310 confident proposals are right against the synthetic truth, and in « à vérifier » the top proposal is right 60 times out of 82, which is exactly why a human decides there.
9. (2:05) "Every line approved by a human. Everything ran on this laptop: no external API." (True: local model, bundled fonts, no outbound call.)

## Q&A defense

| Question | Answer |
|---|---|
| "Odoo already reconciles." | "By reference and amount. This line has no reference and the name in another spelling." Only add "Odoo does not match it" if we actually ran it in a test Odoo. |
| "Banks will build this." | "Banks see their side; the invoice list is in the wholesaler's ERP. Matching needs both." |
| "Why not an LLM?" | "No chat and no outside AI next to bank data. Closed decisions with calibrated confidence; the accountant approves." |
| "Your data is synthetic." | "Yes, as the rules require. The test design was frozen before the model; the held-out set has customers and name families the model never saw. [N real lines tested with consent — only if true.]" |
| "Is the AI even needed?" | "On lines with an invoice number, no: the rule wins and runs first. On lines without one, the model covers about 7 points more than fuzzy name + amount with the same 4 errors, on synthetic data. We show every error, and we sell the review workflow and the abstention, not the model." |
| "What if it matches wrong?" | "Nothing is applied without approval in the pilot. Every decision is reversible and logged with its source row and config version." |
| "Most money is cash / cheques." | "[Payment mix our buyers reported.] Cheque remittances usually come with a slip naming the customer; Bounced Cheque Guard is already in the demo." |
| "Who pays?" | "The finance manager or owner — [quote from conversation #]." |
| "Is processing bank data legal?" | "It stays on the customer's server. We list what ANPDP and a lawyer must confirm; we don't claim compliance." |
| "Did you write this in 36 hours?" | "Yes, with an AI coding assistant, disclosed in the README. No pre-event code in this repo." |

## Risk register

| Risk | Likelihood | Test before scaling | Fallback |
|---|---|---|---|
| Payments mostly cash or cheques | Medium | Payment-mix question in every call | Lead with Bounced Cheque Guard / cheque-slip matching |
| Banks export PDF only | Medium | Ask for a sample | PDF table extraction (next "should" item); manual CSV template |
| Model ties the fuzzy rule on real data | Medium (edge is ~7 points on synthetic) | 20–30 real lines with consent | Sell the workflow + abstention + audit trail |
| Low willingness to pay | Medium | Price question in every call | Starter tier, per-line pricing |
| Legal uncertainty | Low–medium | Lawyer / ANPDP check before real data | On-premise, no transfer |
| Odoo add-ons copy the feature | Medium | Track add-on capabilities | Become the Algerian add-on via resellers |
| Support load of on-site installs | Medium | Time a remote setup | Paid setup, reseller support |
