# MatchPay — Bank Match

> « Chaque virement, son client. Chaque facture, son paiement. »

MatchPay matches every incoming bank payment of an Algerian B2B wholesaler to the right **customer** and **invoice(s)**.
The accountant approves each proposal, and MatchPay exports an import file for the ERP (Odoo layout first; Sage and Excel templates per customer).
Everything runs on the customer's own machine: **no external API, no cloud LLM, no cloud OCR**. Bank Match uses only a local calibrated model. The Rust backend can optionally call two self-hosted LAN models (off by default; see `config/platform.yaml`), and Bank Match never calls them.

Kodikos 3.0, Pool 2 (Data & Business Intelligence). **All data in this repository is SYNTHETIC.**

---

**The project in three points**
1. **Business modular processing** — reusable modules (`classify_line`, `match_rules`, `score_model`, `match_combo`, `route_non_customer`, `detect_cheque_events`, `verify_ledger`) assembled into business processes declared in `config/processes/*.yaml` and executed by `matchpay/runner.py`, with a module-by-module trace of every run. Bank Match and Bounced Cheque Guard are two assemblies of the same modules.
2. **Data collection engine** — `matchpay/collect/discovery.py` scans only the allowlisted folders (`config/sources.yaml`), recognises bank statements, invoice exports and customer lists from their **header only** (CSV and Excel, so Google Sheets exports too; PDFs are detected, extraction is next), proposes a set, and ingests nothing until the admin approves. A kill switch (Sources page, or `enabled: false` in config) stops all folder collection.
3. **BI data platform** — one canonical, traceable financial model (star schema in SQLite, Latin/Arabic name unification, lineage, append-only audit) with the MPA-1 money ledger checked on every run.

Detailed status report, point by point: [`docs/report.md`](docs/report.md). Figma user flow and screens: https://www.figma.com/design/rPIqCMfAOmWpMr4Eln8R6H

## Run it (judges: about 3 minutes)

```bash
make demo            # needs Python 3.11+ and Node 22.17+; opens on http://localhost:8000
# or, with only Docker installed:
make docker          # same app on http://localhost:8000
```

Fastest path for judges: **Vue d’ensemble → Démo guidée** (a 9-step presenter panel that jumps to each key moment). The dashboard then shows what the statement changes for the finance manager (who paid, who to put on credit hold, what to clarify, in DA) and, on this very statement, the invoice-number rule alone versus MatchPay against the synthetic truth.

Or manually: **Sources → Analyser les dossiers autorisés → Approuver** (or **Charger la démo et rapprocher**) → **Vérifier** (review queue, evidence card, approve / correct / reject; keys `J` `K` `A` `R`) → **Exporter**.
**Preuve IA** shows the held-out evaluation. **Données** (pillar 2) shows the data tables, import checks and audit log; **Sources** (pillar 1) imports files.

Other commands:

| Command | What it does |
|---|---|
| `make test` | 30 tests: normalizer, loader, rules, combinations, pipeline, bounced cheques, money invariants on every dataset, API flow, export |
| `make eval` | Re-runs the evaluation on held-out set B → `eval/results.md` |
| `make all-eval` | Regenerates every dataset, retrains on set A, re-evaluates on set B |
| `make serve` | Starts the API + built web app without rebuilding |
| `make rust-demo` | Builds the web app and starts the complete Rust backend on port 8000 |
| `make rust-test` | Runs the Rust unit, Python-parity and HTTP flow tests |
| `make docker-rust` | Builds and runs the self-contained Rust backend image |

**Not hard-coded:** the second demo dataset (`data/demo2`) uses a different bank format (semicolon, `Débit`/`Crédit` columns, `dd/mm/yyyy`, Windows-1256 encoding with Arabic). The profile is detected from the header. You can also upload any three CSV files that use the documented columns (below).

---

## What it does (one decision, money attached)

**Decision:** which customer and which invoice(s) a bank credit closes, and therefore who should be chased and who should stay on credit hold.
**Baseline:** the accountant's current method (invoice number in the label, otherwise search by amount and name).
**Recommendation:** a proposal with calibrated confidence and its evidence. A human approves every line in the pilot.
**Money:** DA left unapplied at month-end, and paid customers wrongly chased or blocked. This is measured with the buyer during the pilot; nothing here measures it yet.

The algorithm (**MPA-1**) is specified with its money inputs, outputs and invariants in [`docs/algorithm.md`](docs/algorithm.md).

```
statement.csv ─► classify line ─► invoice-number rule ─► which customer? ─► which invoices? ─► route ─► human review ─► export
 (per-bank        (payment / fee /   (exact; runs first)   (local model,      (search INSIDE that   (confident / review /
  profile)         cheque rejection)                         calibrated)        customer only)        unmatched / event)
```

* **Rules first.** If the label contains an open invoice number, the rule wins. The AI adds nothing there.
* **Which customer:** pairwise features (token similarity, Jaro-Winkler, consonant skeleton for Arabic↔Latin, coverage, truncation, initials, alias/trade-name, amount fit) → logistic regression → Platt (sigmoid) calibration. Top-2 within 0.10 → human review.
* **Which invoices:** exact single invoice, otherwise subset-sum on integer centimes (≤ 6 invoices, invoices dated before the payment), **only within the chosen customer's open invoices**. More than one valid combination → human review. Partial payments and overpayments are always reviewed.
* **Bounced Cheque Guard** (the same modules chained again): a `REJET CHQ` line is linked to its deposit, and MatchPay proposes the reversal (re-open the invoices, put the customer on credit hold) plus a journal export (411/512).
* **Money ledger (MPA-1):** per line, allocated + unapplied = amount; per invoice, committed + reserved ≤ what is owed (never paid twice, never before it is issued); for the statement, credits = allocated + unapplied. Checked on every run, shown on the dashboard, and exported as `money_ledger.csv`.
* **Every proposal records** its method, confidence, reasons, config version, and source file and row. Every decision and export goes into an append-only audit log.

## Evaluation (SYNTHETIC — read `eval/results.md`)

Held-out set B: 400 customer-payment lines, 80 customers disjoint from training set A, and five name-variant families (H01–H05) that never appear in set A. Thresholds are chosen on set A only. All four systems share the normalizer, the transliteration table, the invoice rule and the invoice search; only the *which customer* step differs.

| On lines **without** an invoice reference (n = 280) | Confident coverage | Customer errors in confident band | 95% upper bound on error |
|---|---|---|---|
| B1 exact name | 33.6% | 0 / 94 | 3.1% |
| B2 fuzzy name | 46.1% | 1 / 129 | 3.6% |
| B3 fuzzy name + amount | 66.1% | 4 / 185 | 4.9% |
| **MatchPay model** | **72.9%** | **4 / 204** | **4.4%** |

Honest reading:
* The model covers about 7 points more than the best simple rule (fuzzy name + amount), with the same number of errors (4). Three of its four errors are deliberately ambiguous "surname + initial" labels where a near-twin customer exists (e.g. `VIR GHERBI S`). Every error is listed in `eval/results.md`.
* The rule wins on lines with an invoice number, which is why it runs first.
* We do **not** claim "99% precision", "AI wins" or "more accurate than accountants". The next evidence step is a 20–30 line real test (written consent, labelled by an accountant outside the team).
* A fix for the near-twin case (an initial-only label plus another customer with the same surname and initial → always review) was tested on a **fresh set C** whose seed was frozen before the rule existed. On C the model made 0 confident errors with or without the rule, and the rule cost 2.2 points of coverage, so under the pre-stated criterion it is **not adopted**. It is available as `near_twin_review` in the config (`eval/near_twin_C.md`, decision D-13).
* The generator and the normalizer were written by the same author, so results on the B-only families are the most honest signal (see `eval/test_design.yaml`, `known_limitation`).

## Architecture (three layers)

| Layer | In this repo | Status |
|---|---|---|
| 1. Collect | `matchpay/collect/` — CSV connector with per-bank profiles (`profiles/*.yaml`), invoices and customers CSV | Built (C1/C2-CSV) |
| 2. Organize | `matchpay/organize/` — normalizer (Arabic/Latin), star-schema store in SQLite (`dim_customer`, `fact_invoice`, `fact_bank_line`, `fact_payment_match`, `meta_lineage`, `audit_log`), amounts in integer centimes | Built (tables Bank Match needs) |
| 3. Serve | `matchpay/extensions/bank_match/` — rules, features, model, combinations, pipeline, export; Bounced Cheque Guard inside the same pipeline | Built |
| UI | `web/` — SvelteKit 3 / Svelte 5 single-page app (French), served by the local API; desktop review table + mobile approval sheet | Built |
| Rust backend | `backend/` — the complete local API, matching, review, exports and static app serving; see [`backend/README.md`](backend/README.md) | Built |
| Enterprise platform (Rust only) | Discovery gate, connector mesh (files, logs, SQLite journals, Odoo JSON-RPC, consented telemetry), BI ontology and catalog, OCEL 2.0 events, async `ai_jobs`, process agent (Format A/B) — UI pages `/catalog` and `/processes`; plan and status in [`docs/plans/enterprise-platform.md`](docs/plans/enterprise-platform.md) | Built; AI tiers tested against mocks only |
| Roadmap only | Odoo XML-RPC adapter, PDF statements, OCR, Short-Pay Resolver, Supplier Statement Match, 3-Way Match | Not built |

```
matchpay/            Python package (API in api.py)
  collect/           connectors + bank profiles
  organize/          normalize.py, store.py
  extensions/bank_match/  rules, features, model, combos, pipeline, export
eval/                test_design.yaml (frozen), generate.py, train.py, baselines.py, evaluate.py, results.md
config/              company_demo.yaml (thresholds, pipelines; hash recorded on every proposal)
models/              bank_match.joblib (trained on set A)
data/                SYNTHETIC datasets: dev_A, test_B, demo, demo2
web/                 SvelteKit app
backend/             Rust workspace (core, collect, platform, automations, server)
tests/               pytest suite
docs/                decision log, business artifacts, evidence templates
```

## Input files (documented columns)

| File | Columns |
|---|---|
| Statement | Defined by a bank profile in `matchpay/collect/profiles/`. `generic_csv`: `date,label,amount,reference` (signed amount). `semicolon_fr`: `Date opération;Libellé;Débit;Crédit;Date valeur` |
| Invoices | `invoice_no, customer_key, date, due_date, amount, residual` (ISO dates; `.` or `,` decimals) |
| Customers | `customer_key, name, aliases` (pipe-separated, Latin or Arabic), `ref` |

The import rejects a file with any bad row (the errors are listed) and keeps two genuine identical payments as two lines. Re-importing the same file is detected.

## Limits (said plainly)

* Synthetic data only. The bank formats of real Algerian banks are **to verify** with real samples (PDF is likely; see the plan, "should" item).
* The Odoo export layout must be checked against each buyer's own import template before the free test (decision F4).
* "Confident" is a sort order for the reviewer, not auto-apply. Auto-apply is a future option after ≥ 300 reviewed real cases.
* No custom authentication: the role switch (Comptable / DAF) is for the demo only, and the role is recorded on each decision.
* Legal items (Law 18-07 as amended, ANPDP declaration, processor contract) are **unverified**. See `docs/business/lean-stack-legal-map.md`.

## Disclosures

* **AI tools:** this repository was written with an AI coding assistant (Claude) during the event. Design decisions are logged in `docs/decision-log.md`.
* **Pre-event code:** none in this repository. The team's earlier `odoo_etl` connector is **not** included or used here.
* **Runtime AI:** Bank Match uses a local scikit-learn model only. Optional self-hosted LAN models (System 1 typed decisions, System 2 reasoning) are off by default, run only in the Rust backend's discovery, catalog and process agent, and fall back to deterministic rules. No data leaves the machine. Fonts are bundled (no Google Fonts call).
