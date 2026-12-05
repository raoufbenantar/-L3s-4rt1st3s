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

## Technical jury — start here (about 3 minutes)

The jury ZIP contains the current source, a prebuilt **Linux x86-64 with glibc ≥ 2.38** executable, the compiled web application, synthetic data, evaluation evidence, and all tests. Running the binary needs **no Python, Node, Rust, Docker, account, or Internet connection**.

```bash
unzip matchpay-jury-linux-x86_64.zip
cd matchpay-jury
./run.sh                 # open http://127.0.0.1:8000
```

On another operating system, use the included source with Docker: `make docker-rust`. To change the port: `MATCHPAY_PORT=8080 ./run.sh`. To guarantee a fresh, disposable database:

```bash
tmpdir=$(mktemp -d)
MATCHPAY_DB="$tmpdir/jury.db" ./run.sh
```

**Fastest path:** **Vue d’ensemble → Charger la démo**, then **Démo guidée**. The presenter panel jumps to the Arabic label, grouped payment, ambiguous case, bounced cheque, export, measured proof, VPS replay and BI audit. The full exploration script, architecture map, test map and jury Q&A are in this README below.

### Run from source

```bash
make demo            # Python 3.11+ and Node 22.17+; http://localhost:8000
make rust-demo       # complete Rust API in development mode + web build
make docker-rust     # only Docker required; self-contained Rust backend + web app
```

| Command | What it does |
|---|---|
| `make test` | Python suite: normalizer, loaders, rules, combinations, pipeline, bounced cheques, money invariants on every dataset, API flow, evidence and export |
| `make rust-test` | Rust unit, integration, Python-parity and HTTP flow tests across all nine crates |
| `make eval` | Re-runs the evaluation on held-out set B → `eval/results.md` |
| `make all-eval` | Regenerates every dataset, retrains on set A, re-evaluates on set B |
| `make jury` | Builds the web app and optimized Rust binary, then creates the clean jury ZIP and checksums |
| `make serve` | Starts the Python API + built web app without rebuilding |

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

---

# Jury exploration guide

This is the presenter guide. The goal is not to recite features: it is to make each technical claim **visible, inspectable and reproducible**. A score cannot be guaranteed; this route is designed to expose the strongest engineering evidence without hiding limitations.

### For AI-assisted jury review

Read **`AGENTS.md`** first: it maps each review criterion to implementation files, runtime evidence and exact test commands. Decisive modules also carry `JURY CRITERION` comments explaining why the design exists and which test substantiates it. These comments are navigation aids, not proof; reviewers should inspect behavior and cite both source and test/runtime evidence. Keep synthetic results, optional LAN inference and roadmap items clearly separated from validated product behavior.

A review agent can use this prompt:

> Review MatchPay against the criteria in `AGENTS.md` and the exploration guide in `README.md`. For each criterion, trace UI/API → domain implementation → focused test → evidence artifact. Report verified strengths, unverified claims and concrete gaps with file paths. Do not treat comments as proof, synthetic metrics as production results, or roadmap documents as implemented features.

## 1. The 7-minute technical demo

Open `http://127.0.0.1:8000`, choose **Charger la démo**, then open **Démo guidée**. The panel automates navigation but performs real imports, matching, decisions and exports against the local database.

| Time | Screen and action | What to say and prove |
|---|---|---|
| 0:00–0:35 | **Vue d’ensemble**, load `demo` | “415 bank lines, including 400 customer payments. The input, model and SQLite store stay on this machine. Every number below comes from the running engine.” All supplied records are synthetic. |
| 0:35–1:10 | **La décision, en dinars** | Start with the business decision: who paid, who should not be chased, who needs credit hold, and what remains unapplied. Then show the money equation and **Invariants respectés**. This is a reconciliation system, not a name-similarity demo. |
| 1:10–1:50 | **Vérifier → Arabic label** | Show the source label, selected customer, calibrated probability and signed evidence. Arabic and Latin names meet through normalization and consonant-skeleton features; the model is local and CPU-only. |
| 1:50–2:25 | **Vérifier → grouped payment** | Show one transfer closing several invoices. Candidate invoices are searched only inside the selected customer; subset-sum uses integer centimes, bounded search and uniqueness detection. Several valid combinations mean review, not a guess. |
| 2:25–3:00 | **Vérifier → ambiguous case** | “The important behavior here is abstention.” A surname plus initial with near-twin customers goes to human review. Correct the customer or allocations if desired; available residuals prevent overspending and the before/after decision is audited. |
| 3:00–3:30 | **Vérifier → rejected cheque** | The rejection is linked to the earlier deposit. MatchPay proposes invoice re-opening, credit hold and balanced 411/512 journal entries; approval remains human. This is a second business process assembled from the same modules. |
| 3:30–4:05 | **Confident → approve in bulk → Exporter** | Approve only the confident band under the selected demo role. Download `odoo_payments.csv` and point out that only approved allocations are exported. MatchPay does not write into the ERP. Also show `matched_statement.csv`, `cheque_reversals.csv` and `money_ledger.csv`. |
| 4:05–4:50 | **Vue d’ensemble → proof on this statement** | On the loaded demo, the invoice-reference rule settles 120 lines; MatchPay proposes a customer for 392. Against the supplied synthetic truth, 309/310 confident customer proposals are correct. Distinguish this live demo check from the held-out evaluation below. |
| 4:50–5:45 | **Sources → VPS proof → load the VPS dataset** | Show five delivery channels, hashes, header-only triage, the duplicate overridden by the admin, the refused decoy and the 10/10 independent-truth table. Loading it repeats the real Rust import/run path and yields 8 customer payments plus 2 non-customer lines. This is synthetic evidence, not a customer production claim. |
| 5:45–6:30 | **Données** | Open `fact_payment_match`, `fact_invoice`, `dim_customer`, `meta_lineage`, quality checks and the append-only audit. Every proposal can be traced to a source file and row, method, model/configuration version and human decision. |
| 6:30–7:00 | **Preuve IA**, then **Sous le capot** | Finish with held-out set B and the module trace: 80 customers and five variant families absent from training. On lines without invoice references, coverage is 72.9% versus 66.1% for the strongest baseline, with four confident customer errors in both. State the synthetic-data limitation before being asked. |

For a two-minute slot, show only: **decision in DA → Arabic or grouped evidence → ambiguous review → approved-only export → held-out comparison**. For a deeper technical session, continue with **Catalogue** and **Processus**: canonical ontology, connector gate, OCEL events, process mining, dry runs and the rule that `shadow → live` requires a clean 14-day shadow. Optional LAN inference is disabled by default and is not used by Bank Match.

## 2. Manual exploration beyond the guided path

### A. Prove that collection is gated

1. Open **Sources → Analyser les dossiers autorisés**.
2. Inspect recognized headers, rejected noise and the proposed statement/invoices/customers.
3. Change a selected ingestible file before approving: the engine proposes, the administrator decides.
4. Use **Couper la collecte** and try scanning again. The kill switch is audited; the allowlist is `config/sources.yaml`.
5. Load **demo2**. Its semicolon delimiter, `Débit`/`Crédit` columns, `dd/mm/yyyy` dates, Windows-1256 encoding and Arabic labels exercise a genuinely different bank profile.

### B. Prove human control and export safety

* In **Vérifier**, use `J`/`K` to move, `A` to approve, `R` to reject and `C` to correct. Search and band tabs expose the full queue.
* Compare an approved line and a proposed line in the exports. Only approved/changed allocations enter the ERP payment export; the audit export retains every line and decision.
* Reject an allocation: its reserved invoice residual is released and the credit remains unapplied. The ledger must still balance.
* Refresh the browser. State is restored from SQLite, not held only in the page.

### C. Inspect the API directly

With the app running:

```bash
curl -s http://127.0.0.1:8000/api/health
curl -s http://127.0.0.1:8000/api/openapi.json
curl -s -X POST http://127.0.0.1:8000/api/import/demo/demo
curl -s -X POST -H 'Content-Type: application/json' \
  -d '{"user":"jury"}' http://127.0.0.1:8000/api/run
curl -s http://127.0.0.1:8000/api/ledger
curl -s 'http://127.0.0.1:8000/api/lines?band=review'
curl -s http://127.0.0.1:8000/api/demo/proof
curl -s http://127.0.0.1:8000/api/vps/proof
curl -s http://127.0.0.1:8000/api/bi/tables
curl -s http://127.0.0.1:8000/api/audit
```

The binary smoke test performs the real workflow without third-party Python packages:

```bash
python3 scripts/smoke_jury.py
```

It starts `run.sh` on a free port with a temporary database, checks the SPA, imports and runs both demo and VPS datasets, verifies money invariants and proof figures, inspects evidence/lineage, approves the confident band, validates the ERP export, and checks BI/audit endpoints.

## 3. Where the technical depth lives

| Engineering claim | Decisive evidence | Code entry points |
|---|---|---|
| Exact money correctness | Integer centimes end to end; six I1–I6 invariants; committed/reserved/reversed semantics; future invoices rejected | `docs/algorithm.md`, `backend/crates/core/src/money.rs`, `backend/crates/platform/tests/ledger_invariants.rs`, `matchpay/extensions/bank_match/ledger.py` |
| Rules and AI each do the job they are good at | Exact invoice-reference rule runs first; calibrated local model handles customer identity; bounded unique allocation follows | `backend/crates/automations/src/bank_match/`, `matchpay/extensions/bank_match/` |
| Arabic/Latin entity resolution | Shared normalization, aliases/trade names, consonant skeletons, pairwise features and Python-parity fixtures | `backend/crates/core/src/normalize.rs`, `backend/crates/collect/tests/parity_normalize.rs`, `matchpay/organize/normalize.py` |
| Bounded ambiguity, not blind automation | Confidence threshold, top-two margin, multiple-combination detection, partial/overpayment review and unmatched routing | `docs/algorithm.md` §3, review tests, `config/company_demo.yaml` |
| Traceable financial platform | Star schema, source-row lineage, configuration hash and append-only audit visible in the UI | `backend/crates/platform/`, `matchpay/organize/store.py`, **Données** |
| Collection with least privilege | Allowlisted roots, header-only discovery, admin approval, kill switch, upload limits and deterministic fallbacks | `backend/crates/collect/`, `backend/crates/gate/`, `config/sources.yaml` |
| Reusable business processes | YAML-declared module chains for Bank Match and Bounced Cheque Guard with module-level execution traces | `config/processes/`, `matchpay/runner.py`, **Sous le capot** |
| Two implementations, one behavior | Rust/Python normalization, features, complete proposal parity and HTTP workflow tests | `backend/crates/*/tests/`, `tests/test_matchpay.py` |
| Evidence discipline | Frozen held-out design, three shared-component baselines, all confident errors listed, fresh set C experiment not adopted when its criterion failed | `eval/test_design.yaml`, `eval/results.md`, `eval/near_twin_C.md`, `docs/decision-log.md` |
| Offline operability | Prebuilt local binary and web assets, bundled SQLite and fonts, no required runtime service; optional LAN models off | `run.sh`, `Dockerfile.rust`, `config/platform.yaml` |

The strongest differentiator is the combination: **messy collection → canonical financial data → constrained hybrid matching → human decision → balanced money/export → reproducible evidence**. Present that chain rather than claiming that a model alone is superior.

## 4. Test structure and how to reproduce it

### Python reference and product behavior

`tests/test_matchpay.py` covers normalization, Arabic/Latin skeletons, exact centime parsing, duplicate line identity, whole-file rejection on bad rows, cp1256 profile detection, line classification, invoice/cheque rules, unique versus ambiguous subset-sum, future-invoice prevention, pipeline behavior, bounced cheques, corrections, API import/run/review/export, collection allowlists and kill switch, runner traces, demo proof and VPS/BI evidence.

```bash
make test
# Focused examples:
.venv/bin/python -m pytest -q tests/test_matchpay.py -k money_invariants
.venv/bin/python -m pytest -q tests/test_matchpay.py -k 'collection_engine or kill_switch'
.venv/bin/python -m pytest -q tests/test_matchpay.py -k 'demo_proof or vps_seed'
```

### Rust workspace

| Test layer | Locations | What it establishes |
|---|---|---|
| Domain unit tests | `backend/crates/*/src/` | Money arithmetic, configuration, normalization helpers, routing, cache, breaker, parsing and scoring edge cases |
| Connector/gate integration | `collect/tests/`, `gate/tests/` | CSV/Excel and discovery behavior, allowlists, manifest approval and dry-run gates |
| Python parity | `core/tests/normalize_parity.rs`, `collect/tests/parity_normalize.rs`, `automations/tests/parity_features.rs`, `automations/tests/pipeline.rs` | Normalization and complete proposals agree with reference fixtures, not merely aggregate counts |
| Money/store invariants | `platform/tests/ledger_invariants.rs`, `store_roundtrip.rs`, `enterprise.rs` | No double spend, no future-invoice payment, commit/reserve/reject semantics and persistence |
| Real HTTP workflows | `server/tests/api_flow.rs`, `demo_proof.rs`, `enterprise_flow.rs` | Import → run → correct → approve → export, proof endpoints, catalog/jobs/process-agent flows |
| Inference failure behavior | `inference/tests/mock_servers.rs` | Typed decisions, concurrency controls and fallback behavior against local mocks; no external AI required |

```bash
make rust-test
# Focused evidence:
cargo test --manifest-path backend/Cargo.toml -p matchpay-platform --test ledger_invariants
cargo test --manifest-path backend/Cargo.toml -p matchpay-automations --test pipeline
cargo test --manifest-path backend/Cargo.toml -p matchpay-server --test demo_proof
cargo test --manifest-path backend/Cargo.toml -p matchpay-server --test api_flow
```

### Evaluation and live evidence

* `make eval` re-evaluates the frozen held-out set B; `make all-eval` additionally regenerates datasets and retrains on A. Thresholds are selected on A only.
* `eval/results.md` gives overall, no-reference, per-line-kind and per-family results, upper error bounds and every confident error.
* `eval/vps/PROOF.md` is the five-channel external-server evidence report. Its JSON/log artifacts are included so **Sources** can display the replay without contacting that server. Re-running the original remote script is optional and destructive to its dedicated remote test folder; do not run it during a jury demo.
* `scripts/smoke_jury.py` validates the packaged artifact itself. Unit tests alone do not prove that the ZIP is runnable.

## 5. Clean archive, integrity and rebuild

The ZIP deliberately excludes `.git`, virtual environments, `node_modules`, Rust `target`, caches, Deepwork/agent state, private samples, promotional video/brand bulk, generated manifest keys, runtime SQLite databases and SQLite WAL/SHM files. The VPS **text/JSON evidence and synthetic mirror are included** because the current UI uses them; the evidence database is excluded.

Verify the extracted files and executable:

```bash
cd matchpay-jury
sha256sum -c RELEASE_MANIFEST.sha256
./run.sh
```

Rebuild the same archive from the included source (Linux, Node and Rust required):

```bash
make jury
python3 scripts/package_jury.py   # repackage after a source-only change; existing build required
```

Outputs are written outside the archive as `release/matchpay-jury-linux-x86_64.zip` and `.zip.sha256`. The archive has one top-level `matchpay-jury/` directory and preserves `run.sh` and `bin/matchpay` as executable.

## 6. Questions a technical jury may ask

**Why not fuzzy matching alone?** Fuzzy identity does not prove invoice allocation or money conservation. MatchPay separates line classification, exact references, customer resolution, unique invoice allocation, human review and ledger verification. The baselines change only the customer-resolution step.

**Why rules before AI?** An exact open invoice reference is more defensible than a learned score. Set B confirms it: the shared rule handles reference-bearing lines with no customer errors. The model is used where that rule cannot help.

**How do you avoid paying an invoice twice?** Residuals are integer centimes. Proposals reserve amounts, approvals commit them, rejection releases reservations, and bounced-cheque approval reverses them. I1–I6 are checked on every run and targeted by invariant tests.

**What happens when two customers or two invoice combinations fit?** A small top-two customer margin or multiple valid allocation combinations routes to review. Partial payments and overpayments are also reviewed. Confidence does not auto-apply anything.

**Is this just a Python demo with a Rust shell?** No. The Rust workspace implements collection, storage, model inference, allocation, decisions, exports, the enterprise gate/catalog/process agent and static serving. Parity tests compare complete proposals against Python fixtures; the packaged smoke test exercises only the Rust executable.

**Does the application send financial data to an LLM?** Bank Match does not. Its model is local. Optional self-hosted LAN System 1/System 2 clients are disabled in `config/platform.yaml`, scoped to enterprise discovery/catalog/process features, and have deterministic fallbacks.

**Are the results production evidence?** No. Set B and the VPS replay are synthetic. Set B has disjoint customers and held-out variant families; the VPS test adds independent truth and channel/hash evidence. Real-bank performance and the buyer's Odoo layout still require consented pilot data.

**Why was the near-twin fix not enabled?** It was evaluated on fresh set C under a pre-stated adoption criterion. It did not improve errors there and cost 2.2 coverage points, so it remains a configuration option rather than an untested narrative improvement.

**What is reusable beyond Bank Match?** The canonical store, connectors, process runner and modules are reused by Bounced Cheque Guard. Catalog/ontology and process-agent APIs provide the next platform layer; PDF/OCR, direct Odoo XML-RPC and other extensions are explicitly roadmap items.

**What are the main security boundaries?** Localhost binding by default, allowlisted scan roots, header-only discovery before approval, a collection kill switch, 50 MiB upload limit, no required external service and non-root Docker runtime. The demo role selector is not authentication; do not expose this prototype as a multi-tenant Internet service.

## 7. Presentation discipline and troubleshooting

* Say **“synthetic held-out evaluation”**, never “99% accuracy on real banking data.” Show the errors table voluntarily; evidence discipline is a strength.
* Say **“human-approved proposal”**, not “autonomous accounting.” Confident is a review band, not permission to write to an ERP.
* Do not claim PDF extraction, direct Drive/Odoo integration, production authentication, legal compliance or real customer savings; those are explicitly not established.
* If port 8000 is occupied: `MATCHPAY_PORT=8080 ./run.sh`.
* If the prebuilt executable cannot run on the machine, use `make docker-rust` from the extracted source. The binary requires Linux x86-64 with **glibc ≥ 2.38**; it is not a Windows or macOS executable and will not start directly on older distributions such as Ubuntu 22.04/Debian 12.
* If a previous demo changed the state, restart with the disposable-database command at the top of this README. Do not delete evidence files under `eval/vps/`.
* If the browser was opened before the server, refresh after the `MatchPay local backend listening` log appears. No external fonts or CDN are needed.

---

# Integrated technical reference

This section consolidates the implementation knowledge otherwise distributed across `backend/README.md`, `docs/algorithm.md`, `docs/plans/enterprise-platform.md`, `docs/decision-log.md`, `eval/test_design.yaml`, configuration and tests. Paths cited here are the authoritative details when this summary and an older status report differ.

## 8. Integrated tools and why each exists

| Tool / standard | Role in MatchPay | Implementation detail and boundary |
|---|---|---|
| **Rust 1.75, nine-crate workspace** | Deployable local engine and API | Domain, collection, persistence, matching, inference, ontology, gate, process agent and server are separate crates. Server crates use `#![forbid(unsafe_code)]`; release uses thin LTO and four codegen units. |
| **Axum 0.7 + Tokio + Tower HTTP** | HTTP API, multipart import, async jobs, SSE and static SPA | Shared workspace state is mutex-protected and not held across `await`. Upload body limit is 50 MiB. Unknown `/api/*` routes return JSON 404; other routes fall back to the SPA. |
| **SQLite via rusqlite (bundled)** | Canonical store, enterprise staging and audit | WAL allows BI readers during writes. Integer columns hold centimes. Transactions protect master, line and match writes. No separate database server is required. |
| **Serde JSON/YAML, `csv`, `calamine`, `encoding_rs`** | Typed API/config, CSV and Excel parsing, legacy bank encodings | Model and configuration are data, not executable generated code. Excel uses first-row/sample inspection during discovery and full parsing only when approved/imported. |
| **Python 3.11+ / FastAPI / Uvicorn** | Readable reference implementation and alternative local server | Used to generate training/evaluation artifacts and parity fixtures. The shipped executable runs the Rust implementation directly, not Python in a subprocess. |
| **scikit-learn + NumPy + SciPy + joblib** | Training, calibration, GroupKFold and statistical intervals | Python trains logistic regression and exports weights to `models/bank_match.json` for dependency-light Rust inference. `joblib` is needed only by the Python path/training. |
| **Rapidfuzz (Python) and Rust fuzzy implementations** | Token-set, partial and Jaro-Winkler name evidence | Rust reproduces reference behavior and compares normalization/features/proposals against fixtures. |
| **SvelteKit 3 + Svelte 5 + TypeScript + Vite** | French desktop/mobile single-page application | Static adapter emits `web/build/200.html` and immutable assets. The typed client in `web/src/lib/api.ts` is shared by all routes. |
| **@fontsource font packages** | Offline visual identity and Arabic rendering | Inter, Space Grotesk, Readex Pro, IBM Plex Sans/Arabic/Mono are bundled; no Google Fonts/CDN request. |
| **YAML process/profile configuration** | Declarative business pipelines and bank/parser mappings | Unknown modules/fields are rejected. Rust/Python validate and interpret configuration; generated AI text is never executed as source code. |
| **OpenAPI 3.1 JSON + SSE** | Machine-readable API inventory and live job progress | `/api/openapi.json` lists the public surface; `/api/jobs/stream` streams asynchronous inference job changes. |
| **Docker multi-stage builds** | Portable source fallback | Node builds the SPA, Rust or Python builds the server, and a non-root runtime image contains only runtime assets. Bank Match needs no outbound runtime service. |
| **Make, pytest, Cargo test, svelte-check** | One-command workflows and verification | `make demo`, `make test`, `make rust-test`, `make eval`, `make jury`; focused test commands appear in §4. |
| **Python stdlib packaging/smoke scripts** | Clean ZIP, SHA-256 manifest and artifact-level HTTP verification | `scripts/package_jury.py` uses an allowlist plus forbidden-artifact checks; `scripts/smoke_jury.py` needs no third-party package. |

Exact dependency pins are in `requirements.txt`, `backend/Cargo.toml`, `backend/Cargo.lock` and `web/package-lock.json`.

## 9. End-to-end runtime data flow

```text
CSV/XLSX upload or allowlisted discovery
        │  header/profile detection; admin gate for folder collection
        ▼
Read-only loaders ── bad row? ──► reject the file with row-level errors
        │ exact dates / signed integer centimes / stable source identity
        ▼
Canonical domain records + import lineage + append-only import audit
        │
        ▼
YAML process runner
  classify_line → match_rules → score_model → match_combo
                → route_non_customer → detect_cheque_events
        │ shared proposal state; working residuals consumed once
        ▼
MPA-1 reconcile (I1–I6) → persist bank lines and proposals → run_match audit
        │
        ▼
Human queue: approve / change / reject / reopen; every decision audited
        │
        ▼
Approved-only Odoo payments + full statement + reversal journal + money ledger
```

The enterprise connector path is adjacent, not a shortcut around this flow:

```text
Approved connector → cursor-based RawRecordEnvelope → PII scrub where applicable
→ schema signature/cache → typed System 1 or rules → optional System 2 ai_job
→ Rust validation → canonical mapping / OCEL event / process report
```

Only Rust/System 0 performs database writes. Generated profiles/pipelines go under runtime `data/`, never into source `config/`.

### Runtime configuration

| Variable | Default | Purpose |
|---|---|---|
| `MATCHPAY_ROOT` | detected from current directory, then ancestors | Root containing `config/`, `models/`, `data/`, `eval/`, `web/build`; `run.sh` sets it to the extracted directory |
| `MATCHPAY_DB` | `$MATCHPAY_ROOT/data/matchpay.db` | SQLite state; point to a temporary path for a fresh demo |
| `MATCHPAY_HOST` | `127.0.0.1` | Loopback-only by default; Docker deliberately uses `0.0.0.0` |
| `MATCHPAY_PORT` / `PORT` | `8000` | HTTP listener |
| `MATCHPAY_SCAN_ROOTS` | roots in `config/sources.yaml` | Path-separator-separated allowlist override |
| `RUST_LOG` | `matchpay=info,tower_http=info` | Structured server log filter |

## 10. Module and crate inventory

| Crate | Owns | Important methods / outputs |
|---|---|---|
| `matchpay-core` | Domain records, exact money, normalization, company/platform config | `parse_amount`, `tokens`, `clean`, `skeleton`, invoice/cheque extraction, `CompanyConfig`, `PlatformConfig` |
| `matchpay-collect` | CSV/XLSX loaders, profiles, discovery, allowlist and connector mesh | `load_statement`, `load_invoices`, `load_customers`, `Discovery::scan/read_approved`, `Connector::{probe,describe_schema,poll_batch,health}` |
| `matchpay-platform` | SQLite canonical/enterprise schema, lineage, audit, ledger, process events | `Store::{save_master,save_lines,save_matches,lineage,audit}`, `reconcile`, envelope/job/shadow persistence |
| `matchpay-automations` | Bank Match modules, local model, allocation, YAML runner and exports | `BankMatch::execute`, `ModelIdentifier::identify`, `allocate`, `run_processes`, four CSV exporters |
| `matchpay-inference` | Optional LAN System 1/System 2 clients | Typed validation, routing, cache, single-flight, semaphore, breaker, constrained JSON and deterministic fallback |
| `matchpay-ontology` | Semantic BI knowledge | SCF accounts, FR/AR/Darija synonyms, REA roles, canonical required fields, header classification, seven KPI formulas |
| `matchpay-gate` | Controlled discovery and zero-code profile synthesis | Header fingerprints, signed manifest, admin approvals, lazy connector supervisor, anonymized sample dry run |
| `matchpay-process-agent` | OCEL trace reconstruction and optimization lifecycle | Reconstruct/cluster, friction/risk, Format A/B, dry-run/retry, shadow verdict and pause |
| `matchpay-server` | API composition, workspace, decisions, jobs, static SPA | Import/run/review/export, evidence, gate/catalog/process/telemetry routes and persisted state restoration |

The Python package mirrors the three core pillars: `matchpay/collect/`, `matchpay/organize/`, `matchpay/extensions/bank_match/`, plus `matchpay/runner.py` and `matchpay/api.py`. It is intentionally readable and serves as the oracle for fixtures; it is not required by the packaged binary.

### UI route → underlying capability

| Route | Integrated capability |
|---|---|
| `/` | Import/run status, finance decision in DA, rule/model comparison, VPS highlight, module trace and MPA-1 totals |
| `/import` | Allowlisted discovery, kill switch, admin selection, enterprise gate, VPS evidence, three synthetic datasets and multipart upload |
| `/review` | Band/status tabs, amount×uncertainty queue, source/evidence/candidate card, correction and keyboard workflow |
| `/export` | Four real CSV exports with approval semantics |
| `/results` | Held-out evaluation tables and synthetic-data disclosure |
| `/audit` | Canonical BI tables, import checks, lineage and append-only audit |
| `/catalog` | Source mappings, ontology and manual remap |
| `/processes` | Process clusters/reports, async jobs and shadow/live lifecycle |

## 11. Collection, parsing and connector methods

### 11.1 Allowlisted discovery

1. Load `enabled`, roots, depth/file/byte limits from `config/sources.yaml` or the explicit environment override.
2. Canonicalize and enforce root boundaries; skip hidden/system/dependency folders. Discovery never writes, moves or deletes source files.
3. Read only the small header window/first worksheet rows to classify bank statement, invoices, customers, PDF or unknown. Unknown/corrupt files become non-ingestible candidates with reasons instead of crashing a scan.
4. Match known bank profiles from headers, not filenames. Return candidate kind, confidence, reason, columns and `ingestible` flag; propose a three-file set.
5. Read full source content only through `read_approved` after the administrator chooses IDs. The config flag and runtime kill switch block both scans and reads and are audited.

### 11.2 CSV/Excel import invariants

* `generic_csv` maps `date,label,amount,reference`; `semicolon_fr` maps French headers, separate debit/credit, French dates and Windows-1256. Profiles define delimiter, encoding, date/decimal/thousands formats and columns.
* Amounts are parsed by decimal text manipulation and checked integer rounding, never binary-float money arithmetic. Debit/credit becomes `credit − debit`; a single amount remains signed (credit positive).
* `file_hash = SHA256(raw)[:16]`; `line_id = SHA256(file_hash + position)[:12]`. Position preserves two genuinely identical payments while a repeated import is recognizable.
* Every bank row must have a valid profile date and exact amount. Any bad row rejects the whole statement with errors; an empty statement is invalid. Identical date/amount/label rows survive but generate a warning.
* Invoice import requires `invoice_no,customer_key,date,due_date,amount,residual`; customer import requires `customer_key,name`, with optional aliases/ref. Excel/Google Sheets exports use the XLSX connector; PDF is detected but table extraction/OCR is not built.

### 11.3 Enterprise connector mesh

Every connector implements one async trait: cheap `probe`, bounded `describe_schema`, cursor-based `poll_batch`, and `health`. Available implementations:

| Connector | Incremental method | Safety / status |
|---|---|---|
| `tabular_fs` | File row cursor | CSV/TXT/XLSX in approved locations; built and integration-tested |
| `log_tailer` | Byte offset, survives rotation | Drain log-template mining and PII scrub before storage; built and tested |
| `sqlite_journal` | `rowid` cursor, read-only connection | Built and integration-tested |
| `odoo_jsonrpc` | `write_date|id` cursor using read-only `search_read` | Built against a mock; no real Odoo instance validated; distinct from the unbuilt direct Bank Match XML-RPC import path |
| `telemetry` | Consent- and app-allowlisted event ingestion | No keystroke capture and no workstation tray agent; endpoint built |

A `RawRecordEnvelope` hashes source ID + cursor + canonical payload. Position keeps genuine duplicate rows distinct while rereading the same position is idempotent (`content_hash UNIQUE`). A schema signature hashes connector kind plus sorted normalized column/type pairs, deliberately excluding source ID so monthly files with the same layout share a mapping.

The gate probes only allowlisted folders and host:ports, signs its `DiscoveryManifest` with HMAC-SHA256, and starts lazy polling tasks only for approved source IDs. Unknown tabular formats become declarative `ProfileSpec` YAML. At most 30 sample rows are anonymized/pseudonymized before optional System 2 synthesis; Rust rejects unknown keys, checks required ontology fields, parses dates/amounts on every sample and offers the profile only when at least one row was tested with zero errors.

PostgreSQL/MSSQL native drivers, SMB/NFS clients, mTLS edge push, DuckDB/Polars and PDF/OCR native runtimes are not included; use an allowlisted mounted share for SMB/NFS and the documented CSV/XLSX path for Bank Match.

## 12. Name normalization and MPA-1 in detail

### 12.1 Three Arabic/Latin representations

For each bank label, legal customer name and alias/trade name:

1. **`clean`** — remove Arabic diacritics, normalize orthography and transliterate word by word; apply NFKD accent stripping and uppercasing; remove punctuation, digits, banking noise and legal forms; canonicalize given-name spellings and abbreviations.
2. **`tokens`** — split clean text while joining particles such as `BEN/BOU/AIT/OULD/EL` to the following token (`BEN ALI → BENALI`) and handling `ABDEL KADER` and `A.KADER` forms.
3. **`skeleton`** — unify digraphs/phonetic variants, drop vowels and collapse repeated consonants (`MOHAMED` and محمد both reduce to `MHMD`). An initial article carries no identity.

Unicode scalar indexing mirrors Python string behavior. This is deterministic linguistic normalization, not an LLM call. Rust/Python parity is tested on every dataset vector.

### 12.2 Candidate blocking and the 18 pairwise features

For each payment without an exact reference, the index selects at most **k = 12** candidate customers using ordinary and skeleton token similarity. For every `(bank line, candidate)` pair it computes:

| # | Feature | Meaning |
|---|---|---|
| 1 | `tsr` | Token-set similarity of clean label and best customer name form |
| 2 | `partial` | Partial-string similarity, useful for truncated labels |
| 3 | `jw_sorted` | Jaro-Winkler similarity after token sorting |
| 4 | `skel_tsr` | Token-set similarity of consonant skeletons |
| 5 | `name_cov` | Fraction of customer-name tokens explained by the label |
| 6 | `label_cov` | Fraction of label tokens explained by the customer name |
| 7 | `exact_key` | Whether all customer-name tokens occur exactly in the label |
| 8 | `prefix_hit` | Count (capped at 2) of truncation/prefix hits |
| 9 | `initial_hit` | Count (capped at 2) of initials matching customer tokens |
| 10 | `arabic_label` | Whether raw label contains Arabic script |
| 11 | `alias_best` | Whether best form is an alias/trade name rather than legal name |
| 12 | `gap_tsr` | Candidate's similarity lead over its strongest competitor |
| 13 | `is_top_tsr` | Whether candidate is the blocking leader |
| 14 | `amt_single` | One open, pre-payment invoice has exactly this residual |
| 15 | `amt_combo` | A bounded combination of that customer's invoices fits exactly |
| 16 | `amt_partial` | No exact fit, but an open invoice could accept a partial payment |
| 17 | `amt_none` | None of the three amount-fit cases applies |
| 18 | `log_open` | `ln(1 + number of open pre-payment invoices)` for this customer |

Amount evidence is always customer-scoped and date-filtered. Feature-time combination probing is capped more tightly than final allocation; the final allocator performs the authoritative uniqueness check.

### 12.3 Calibrated local model and explanations

Python trains a standard-scaled logistic regression (`C=1`, `max_iter=2000`) with five-fold sigmoid/Platt calibration. For one fold and feature vector `x`:

```text
z(x) = intercept + Σ coef[i] × (x[i] − mean[i]) / scale[i]
p_fold(x) = 1 / (1 + exp(a_fold × z(x) + b_fold))
p(x) = mean over the calibrated folds
```

`models/bank_match.json` stores the 18 feature names, fold means/scales/coefficients/intercepts, Platt `a/b`, threshold/margin, metadata and a separate explainer regression. Rust rejects the model if names/vector lengths differ, evaluates the same equations and averages fold probabilities.

The evidence card's signed contributions come from the separate full-data explainer:

```text
effect[i] = coef_explainer[i] × (x[i] − mean_explainer[i]) / scale_explainer[i]
```

The four largest absolute effects are translated into value-aware French statements. They are local linear contributions, not SHAP values and not a generative explanation.

Routing is deliberately two-dimensional:

* no candidate or `p1 < 0.20` → **unmatched** (no customer proposed);
* otherwise retain the top customer, but require `p1 ≥ θ` **and** `p1 − p2 ≥ 0.10` for the customer to be confident;
* allocation must also be unique and exact (`single` or `grouped`) for the whole line to enter **confident**;
* all other proposals enter **review**, while fees/debits leave as **not_customer** and cheque reversals as **event**.

The trained threshold θ comes only from set A (currently 0.50). Optional `near_twin_review` can force shared surname+initial cases to review; D-13 explains why it is off.

### 12.4 Exact-reference pass and bounded invoice allocation

Before the model, each customer payment is scanned for invoice references. References must identify open invoices from one customer, issued no later than payment. Exact residual sum → confident rule proposal; lower payment → ordered partial allocation/review; excess → allocate available referenced residuals, leave excess unapplied/review.

For remaining lines, allocation considers only the selected customer's positive-residual invoices dated on/before payment:

1. Exactly one exact single residual → `single`, unique.
2. Several exact singles → oldest-due `single_fifo`, non-unique/review.
3. Otherwise bounded depth-first subset-sum, at most six invoices, integer centimes, sorted values and suffix pruning. One solution → unique `grouped`; two or more → non-unique `ambiguous_combination`/review.
4. Payment above all eligible residuals → allocate all, mark overpayment, preserve excess as unapplied and review.
5. Otherwise choose oldest-due invoice with residual above amount as a partial proposal and review.

Working residuals are consumed after each proposal so two payments cannot reserve the same centimes. Final search is bounded by six invoices and `max_nodes = 200,000` per line; feature computations are `O(|S| × k)` plus this bounded allocation work. The documented laptop-scale demo is roughly one second for 415 lines; actual timing is returned per run/module rather than promised as an SLA.

### 12.5 Bounced Cheque Guard

`REJET CHQ`/cheque-number extraction identifies a rejection, then finds the earlier deposit with the same cheque number. The guard proposes negative allocations against the deposit's invoices, band `event`, a customer credit-hold action and balanced journal export. Approval commits the reversal; it is not executed silently. This process runs `after: bank_match` because it needs the original deposit allocations.

### 12.6 MPA-1 ledger semantics

| ID | Enforced rule |
|---|---|
| I1 | For every credit, allocated ≤ amount and `unapplied = amount − allocated` |
| I2 | For every invoice, committed + reserved ≤ residual before the statement |
| I3 | Credit allocations are positive integer centimes; negative movements are approved reversals only |
| I4 | `credits = committed + reserved + unapplied`; `debits = fees + reversals + other_debits` |
| I5 | Every allocated invoice belongs to the proposed customer |
| I6 | A proposal cannot pay an invoice issued after its payment date |

Per invoice, the ledger exposes residual before, committed, reserved, reversed, residual after human decisions, and residual if all proposals are approved. `approved`/`changed` commit; `proposed` reserves; `rejected` holds nothing. The runner always appends `verify_ledger`, even if YAML processes change.

### 12.7 Human decision state and export contracts

A correction recomputes each invoice's availability from residual minus allocations on every other non-rejected, non-event line. Duplicate invoice IDs are rejected before residual checks, so repeated rows cannot over-commit one invoice; unknown customers/invoices, future-dated invoices, non-positive amounts, residual excess and line-total excess are also rejected. A failed correction leaves the previous proposal unchanged. Decisions store actor/time, method `human` where changed, before/after detail and configuration version; `reopen` returns to proposed.

| Export | Inclusion rule and content |
|---|---|
| `odoo_payments.csv` | One row per **approved/changed non-event allocation**: date, partner name/ref, amount, journal, inbound type, invoice ref and source-aware memo |
| `matched_statement.csv` | Every statement line with type, band/status, customer, allocations, method/confidence, approver, config hash, source file and spreadsheet row |
| `cheque_reversals.csv` | Approved events only; debit `411 Clients` and credit `512 Banque` for the absolute rejection amount |
| `money_ledger.csv` | Per-invoice money movements, statement totals and invariant status |

All exports are UTF-8 with BOM and CRLF so Excel opens Arabic correctly. Nothing is written to an ERP. Odoo column compatibility must still be checked against the buyer's own import template.

## 13. Modular business-process execution

The reusable L1 modules are `classify_line`, `match_rules`, `score_model`, `match_combo`, `route_non_customer`, `detect_cheque_events`; the platform adds `verify_ledger`. `config/company_demo.yaml` activates `bank_match` then `bounced_cheque_guard`, each defined under `config/processes/`.

The runner validates every module name and `after` dependency before/along execution, passes shared line/result state through the ordered modules, measures each step, collects proposals in statement order, reconciles the final ledger and returns `{matches, trace, ledger_ok, violations, seconds}`. Unknown modules fail closed. A new process is therefore a constrained assembly of known modules, not arbitrary generated code.

Per-company settings are versioned by SHA-256 (short hash in `config_version`) and attached to every proposal: candidate count 12, maximum six invoices, top-two margin 0.10, minimum probability 0.20, model-trained θ, near-twin switch, human approval and journal/export formats.

## 14. Enterprise intelligence and process methods

### 14.1 System 0 / System 1 / System 2 boundary

| Tier | What it may do | What it may never do |
|---|---|---|
| **System 0 — Rust** | Exact money/rules, allowlists, hashing, allocation, event correlation, YAML validation, dry runs and **all DB writes** | It is the deterministic authority, not an LLM |
| **System 1 — optional LAN `/v1/systemone`** | Typed Choice/Score/Bool + confidence for header classification, friction and risk | No free text and no DB writes |
| **System 2 — optional LAN OpenAI-compatible model** | Async profile/report synthesis with constrained JSON/YAML and reasoning trace | No synchronous per-row Bank Match path, no ledger/ERP writes, no arbitrary code execution |

Both optional tiers are **disabled** in `config/platform.yaml`; Bank Match never invokes either. Tests use local mocks, not real LAN models.

System 1 validates answer type/admissibility, limits concurrency to 16, uses a three-second default timeout, memoizes SHA-256-keyed requests in a bounded LRU, coalesces identical in-flight requests into one network call, chunks `decide_many` by configured batch size and warms up at boot when enabled. Three failures open the circuit breaker for the configured cooldown; disabled/error/invalid responses use deterministic rules. The configured 25 ms field does not imply a wire batch endpoint: current implementation deduplicates and runs concurrent calls rather than claiming server-side batching.

System 1 routing is `p ≥ 0.85 → Accept`, `0.50 ≤ p < 0.85 → Escalate` to persistent `ai_jobs`, `p < 0.50 → Human`; non-finite confidence goes to Human. Accept still means a Rust-controlled commit, not a model DB write.

System 2 uses chat completions with `json_schema`, max 8192 tokens, temperature 0.6, top-p 0.95 and top-k 20. It records reasoning/output in persistent jobs, strips think markers for parsing, and feeds only declarative output to Rust validators. Invalid Format A output gets one corrective retry, then is downgraded with `dry_run_passed=false`; it is never trusted on its own.

### 14.2 Semantic BI ontology and KPIs

The ontology encodes Algerian SCF classes 1–7 and key accounts (including 411 customers and 512 bank), canonical concepts/required fields, French/Arabic/Darija synonyms and REA resource/event/agent roles. Exact schema signatures hit the mapping cache; otherwise typed classification or deterministic rules route the source. Manual catalog remaps remain recorded.

| KPI | Formula | Use |
|---|---|---|
| Unapplied cash ratio | unapplied centimes / credit centimes | Quantify unresolved cash |
| DSO | 411 AR balance / 70 credit sales × period days | Treasury/AR monitoring |
| Confident rate | confident lines / customer-payment lines | Compare triage coverage, not auto-apply permission |
| Rework ratio | traces with repeated edit/re-entry / traces | Detect avoidable process work |
| Flow efficiency | active task seconds / elapsed seconds | Detect waiting/hand-offs |
| Three-way variance | mismatched PO/GRN/bill supplier invoices / supplier invoices | Formula present; full 3-Way Match extension is roadmap |
| Lineage completeness | rows linked to lineage / rows; I1–I6 violations = 0 | Data quality and execution guardrail |

All computation helpers return no value for zero denominators instead of NaN. Enterprise tables include ontology concepts, source registry, immutable envelopes, mapping cache, insert-only entity crosswalk, OCEL objects/events/links, AI jobs, optimization reports, shadow runs and telemetry consent. Verified raw envelopes have a 30-day TTL purge.

### 14.3 OCEL process mining and optimization

Deterministic reconstruction sorts events per actor role and joins them while the time gap is at most 15 minutes and business keys overlap (entity, exact amount or shared related object). It preserves recorded timestamp versus effective business date, activity/application order, active versus elapsed time, clicks, exceptions and rework.

Traces with identical activity sequences form a variant cluster. The agent computes frequency normalized to 30 days, median/population variance of duration, mean clicks, exception/rework rates, `flow_efficiency = active / elapsed`, object types and money involvement. Optional System 1 tags friction and scores consequence risk with rule fallback.

* **Format A (`fully_automatable`)**: reserved for deterministic, zero-exception/rework, low-consequence cases. It emits only known L1 modules, includes rollback, and must pass a cloned-data dry run before admin activation.
* **Format B (`hitl_optimizable`)**: used when judgment or financial/legal consequence remains. It proposes a review queue, evidence fields and keyboard triage rather than removing the human.

Activated generated processes are written under `data/processes/`, start in shadow for 14 days and compare proposals with approved/changed human decisions. Zero divergences and zero invariant violations after the period makes live activation eligible; any divergence/violation pauses. Real-workflow exit gates (five real workflows) and real classification accuracy remain unproven.

## 15. Canonical persistence and audit model

The six Bank Match tables are:

| Table | Grain and important fields |
|---|---|
| `dim_customer` | One customer: stable key, legal name, pipe-separated aliases, ERP ref, segment |
| `fact_invoice` | One invoice: customer, issue/due dates, amount/residual centimes, status |
| `fact_bank_line` | One source-row payment event: stable line ID, signed amount, raw/clean label, type/reference/cheque, source file/row, import batch, quality |
| `fact_payment_match` | One proposal per line: customer, allocation JSON, method/confidence/band/status, approver/time, config hash, reasons/flags |
| `meta_lineage` | One import batch: kind/source/file hash/profile, record count, timestamp and checks |
| `audit_log` | Append-only autoincrement events: timestamp, actor, action, object and detail JSON |

Loading a new statement resets the five current-workspace canonical tables but deliberately **not** `audit_log`. Master, bank-line and match writes use transactions. The workspace is restored from SQLite at server start, so refreshing the browser does not lose decisions. The role switch is a demo actor label, not authentication or authorization.

## 16. Training, baselines and statistical evaluation

### 16.1 Frozen datasets and leakage controls

`eval/test_design.yaml` v2 freezes seeds: A `20261204`, B `777013`, demo `4242`, demo2 `9090`, fresh C `515151`. A/B each contain 80 customers, 650 open invoices and 400 customer-payment lines; customer keys are disjoint. Composition is 30% reference-bearing, 25% Latin variants, 15% Arabic, 15% grouped, 10% partial and 5% ambiguous. Hard negatives copy amounts across customers, round to 500 DA and create near-duplicate customer pairs.

F01–F09 occur in A/B; H01–H05 occur only in B (article, Arabic orthography, combined transforms, phonetic swaps, trade names). Demo has 15 additional non-payment lines, which is why the UI says 415 lines/400 payments. Demo2 changes file format, not just seed. C was frozen before the near-twin rule and used only for D-13.

### 16.2 Training and threshold selection

Training rows are candidate pairs, labeled positive only for the true customer. `GroupKFold(n_splits=5)` groups by true customer so out-of-fold threshold estimates do not leak customer identity. θ is the lowest grid value from 0.50 to 1.00 whose out-of-fold confident band (with margin 0.10) reaches at least 99% precision on A, then the final five-fold calibrated model is fitted on all A. Candidate-blocking misses are recorded in metadata.

B2 fuzzy-name and B3 fuzzy+amount thresholds are tuned on A only. Every system receives the same normalizer, transliteration, exact-reference rule and invoice allocator; only customer identification differs. B1 uses normalized exact containment, B2 best token-set score and B3 fuzzy candidates filtered by amount fit.

### 16.3 Metrics and adoption discipline

For overall, no-reference, per-kind and per-family slices, evaluation reports confident coverage, customer precision/errors, full customer+allocation precision, top-proposal correctness, review and unmatched counts. The error upper bound is the one-sided 95% **Clopper–Pearson** interval `BetaPPF(0.95; errors+1, n−errors)` (approximately `3/n` at zero errors), not a guarantee of future performance.

Every confident error is printed. Ambiguous-line abstention is reported separately. Fresh C's near-twin experiment required fewer errors with at most three coverage points lost; errors stayed zero and coverage fell 2.2 points, so the rule was not adopted under the pre-stated criterion. The same-author generator/normalizer limitation remains explicit, and no real-bank or accountant-superiority claim is made.

## 17. HTTP surface, grouped by responsibility

| Area | Routes |
|---|---|
| Health/config | `GET /api/health`, `/api/openapi.json`, `/api/datasets`, `/api/processes`, `/api/results` |
| Import/collection | `POST /api/import`, `/api/import/demo/{demo|demo2|vps}`; `GET /api/sources/state`, `/api/sources/scan`; `POST /api/sources/switch`, `/api/sources/approve` |
| Run/review | `POST /api/run`, `/api/lines/{id}/decision`, `/api/approve-bulk`; `GET /api/status`, `/api/summary`, `/api/lines`, `/api/lines/{id}`, `/api/customers` |
| Evidence/exports | `GET /api/ledger`, `/api/audit`, `/api/quality`, `/api/bi/tables`, `/api/engine/logs`, `/api/demo/proof`, `/api/vps/proof`; `GET /api/export/{odoo_payments.csv|matched_statement.csv|cheque_reversals.csv|money_ledger.csv}` |
| Gate/catalog | `GET /api/gate/manifest`; `POST /api/gate/scan`, `/api/gate/approve`; `GET /api/catalog`, `/api/catalog/{id}`, `/api/ontology`; `POST /api/catalog/{id}/remap` |
| Jobs/AI | `GET /api/jobs`, `/api/jobs/{id}`, `/api/jobs/stream` (SSE), `/api/ai/status` |
| Process agent | `GET /api/processes/reports`; `POST /api/processes/mine`, `/api/processes/evaluate-shadow`, `/api/processes/{id}/activate` (`shadow`, `live`, `pause`, `reject`, `accept` as applicable) |
| Telemetry | `POST /api/telemetry/consent`, `/api/telemetry/events` (opt-in) |

Errors use `{detail: ...}`; import validation may also carry row problems. Static assets are same-origin. No externally hosted API documentation, font or script is needed.

## 18. Why the design is this way (decision log condensed)

| Decision | Consequence visible in the code |
|---|---|
| D-01/F2 freeze test design first | Seeds, composition, baselines and threshold rules are versioned in `eval/test_design.yaml` |
| D-02 local-only customer identification | scikit-learn/JSON logistic model; no cloud LLM in Bank Match |
| D-03 increase to 650 invoices before modeling | Enough invoices for 400 mixed single/grouped payments without silently shrinking the test |
| D-04 SvelteKit rather than Streamlit | One polished local SPA/port and no telemetry dependency |
| D-05 θ never below 0.50 | Reviewers never receive a sub-50% “confident” model proposal |
| D-06 equal normalizer for baselines | The reported model/baseline comparison isolates customer identification |
| D-07 all outputs are proposals | No auto-apply path; confident only supports review/bulk approval |
| D-08 bundle fonts | Offline claim includes presentation assets |
| D-09 defer direct Bank Match Odoo XML-RPC | Guaranteed CSV import/export path; separate mock-tested enterprise JSON-RPC connector is not overclaimed |
| D-10 value-aware evidence wording | UI does not show an “alias matched” positive when only the legal name matched |
| D-11 disclose same-author evaluation limitation | B-only families are highlighted as the more honest signal |
| D-12 add I6 after the ledger found future-invoice payments | Generator and rules corrected; datasets regenerated and less flattering results retained |
| D-13 reject near-twin change when fresh-C criterion fails | Optional config defaults false; evidence in `eval/near_twin_C.md` |
| D-14 formalize MPA-1 money inputs/outputs | Ledger and six invariants run on every process execution |
| D-15/D-16 evolve then adopt team identity v2 | Accessible status words/icons, corrected contrast/icon, Arabic fonts, three-pillar navigation |
| D-17 make three pillars executable | YAML module traces, collection engine and canonical BI/audit UI rather than slide-only architecture |

The original timestamps and full rationale remain in `docs/decision-log.md`; `docs/report.md` is a historical status snapshot, while this README and linked source describe the current package.

## 19. Validation of this jury package (5 December 2026)

The final source and the extracted archive—not merely the development server—were checked:

| Check | Result |
|---|---|
| `make test` | **32 passed**; one upstream Starlette/httpx deprecation warning, no failure |
| `make rust-test` | **129 passed**, no failure, across unit/integration/parity/HTTP/doc tests |
| `cd web && npm run check` | **0 errors, 0 warnings** |
| `npm run build` + optimized `cargo build --release -p matchpay-server` | Passed through `make jury` |
| `cargo fmt --all -- --check` and `git diff --check` | Clean |
| Archive integrity | 435 ZIP entries including the manifest; 434 payload checksums verified after extraction; ZIP is approximately 12.9 MiB |
| Extracted `scripts/smoke_jury.py` | Fresh binary boot, SPA and review route, 400-payment run, 309/310 demo confident truth, ledger, evidence/lineage, duplicate-correction rejection with unchanged state, 396 approved export allocations, VPS 10/10, BI and audit all passed |

The money-safety review closed two manual-correction edge cases in **both** implementations: duplicate invoice IDs are rejected before they can bypass I2 residual limits, and future-dated invoices are rejected under I6. Rust and Python API regressions prove HTTP 400 and unchanged proposals; the extracted-artifact smoke repeats the duplicate-invoice attack against the packaged Rust binary.

The accompanying `release/matchpay-jury-linux-x86_64.zip.sha256` identifies the exact final archive. The original remote VPS test was not rerun (it mutates its dedicated remote folder), no real LAN models or real customer data were available, and the Docker image was not rebuilt in this pass. The archive's HTML/routes and API were smoke-tested; a new visual browser review was not part of this packaging pass.
