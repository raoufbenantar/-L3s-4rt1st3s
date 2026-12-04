# MatchPay — detailed report of what exists

Fri 4 Dec 2026, morning. Scope: everything in `/home/bvnks/kodikos/matchpay`, read against the final plan (`../matchpay-final-plan.md`), the three-pillar product logic (§0ter) and the Kodikos 3.0 rubric.
Status legend: **BUILT** (in the repo, tested), **PARTIAL** (some of it built), **NOT BUILT** (documented or planned only), **TEAM** (only the team can produce it).

---

## 1. Summary

MatchPay is organised as **three pillars**: **Collect** the customer's financial data → **Organize** it into one clean, BI-ready financial data layer → **Serve** high-value decisions as extensions on top of it. The first extension is **Bank Match**: each incoming bank payment is matched to its customer and invoice(s), with a human approving every line.

| Pillar | What the plan calls it | Status today | Pitch-safe sentence |
|---|---|---|---|
| **1. Collect** | Exploring agent + connectors | **PARTIAL→BUILT core**: collection engine (scan allowlisted folders, classify by header, admin approves; CSV + Excel incl. Google Sheets exports) and file connectors built; PDF extraction, Drive/Odoo connectors **NOT BUILT** | "Today we collect from the files every wholesaler already has: bank CSV exports and ERP exports. The connector interface is in place; the next connectors are Odoo and bank PDFs." |
| **2. Organize** | BI data platform (canonical star schema, quality, lineage) | **PARTIAL→BUILT for Bank Match**: normalizer, star-schema tables, import checks, lineage, audit log and money ledger are built; the other tables and the verification layers L5–L9 are not | "Every record lands in the same tables for every customer, with its source row, quality checks, and who approved it." |
| **3. Serve** | Extensions (Bank Match, Bounced Cheque Guard, Short-Pay Resolver, Supplier Statement Match, 3-Way Match…) | **BUILT**: Bank Match and Bounced Cheque Guard. **NOT BUILT**: the others (Short-Pay only flags partial payments) | "The first extension, Bank Match, is live in the demo; Bounced Cheque Guard runs on the same modules." |

Engineering health: **30/30 tests pass**. A fresh copy installs with plain `pip` + `npm` and builds. `make demo` and `make docker` both run. Python ≈ 3,000 lines (engine + eval + tests); web app ≈ 3,200 lines (26 files). **No external calls** at runtime: local model, bundled fonts, API docs page disabled because it loads from a CDN.

Biggest gaps, in rubric order: **customer evidence (B1, tie-breaker #1)** is still empty because it needs real conversations; **Figma** (P3/P4) needs the connector authorized; **pillar 1 is thin** compared with the plan; **nothing is committed to git yet**.

---

## 2. Pillar 1 — Collect

Plan (§0ter, §18): an exploring agent proposes data sources on the customer's machine, the admin approves an allowlist, and read-only connectors read only what is approved, with logging and a kill switch.

| Item (plan §18) | Status | Where / notes |
|---|---|---|
| C1 Spreadsheets (CSV upload, invoices, customers) | **BUILT** | `matchpay/collect/csv_loader.py`; upload in the app (Importer); documented columns in the README |
| C2 Bank statement CSV with a per-bank profile | **BUILT** | `collect/profiles/generic_csv.yaml`, `semicolon_fr.yaml` (Windows-1256, Débit/Crédit, dd/mm/yyyy). Profile auto-detected from the header |
| Validation at import (L0/L1) | **BUILT** | Bad rows reject the whole file with row-level errors; amounts parsed exactly to centimes; identical lines kept but flagged; re-import of the same file detected (file hash) |
| Stable line identity | **BUILT** | `line_id` = file hash + position, so two genuine identical payments survive |
| C2 bank PDF / MT940 / CAMT / OFX | **NOT BUILT** | Bank formats of Algerian banks are **unknown until we get real samples** (ask in every call) |
| C3 Odoo XML-RPC adapter (`odoo_etl`) | **NOT BUILT** | Deliberately not included (pre-event code; go/no-go was Fri 18:00). CSV path is the guaranteed one |
| C4–C11 (vendor exports, read-only DB, PDF/OCR, field forms, email, bank API, process events) | **NOT BUILT** | Roadmap only. C11 "process discovery" was removed from customer-facing material (decision F5) |
| **Collection engine** (proposes sources, admin approves) | **BUILT** | `matchpay/collect/discovery.py`: scans only `config/sources.yaml` roots, reads headers only, classifies (bank statement / invoices / customers / PDF / unknown), proposes, ingests after approval; refuses files outside the allowlist; audited. Demo inbox `data/inbox` (SYNTHETIC). Never autonomous |
| Sources screen: allowlist, approval, kill switch | **BUILT** — allowlist in `config/sources.yaml`, approval and « Couper la collecte » in the Sources page (`enabled: false` in config is a hard off); every switch is audited |

**Honest gap:** pillar 1 is the thinnest. The pitch should present it as "files today, the connector interface is ready, Odoo and PDF next" and must not show an agent that does not exist.

---

## 3. Pillar 2 — Organize (the data platform)

| Item (plan §0ter, §20) | Status | Where / notes |
|---|---|---|
| Canonical model, amounts in integer centimes | **BUILT** | `matchpay/schema.py` |
| `dim_customer` (with Latin/Arabic aliases, trade names) | **BUILT** | SQLite, `organize/store.py` |
| `fact_invoice`, `fact_bank_line` (label_clean, line_type, quality_score, source row) | **BUILT** | same |
| `fact_payment_match` (method, confidence, band, status, approved_by, config_version, reasons) | **BUILT** | same |
| `meta_lineage` (import batch, file hash, profile, checks) + append-only `audit_log` | **BUILT** | Shown in the app (Journal page) |
| `fact_cheque_event`, `fact_supplier_doc`, `dim_date/bank/supplier/product`, `meta_quality` | **NOT BUILT** | Documented only (B6 lean decision: build only what Bank Match needs) |
| Arabic/Latin normalizer (transliteration, given-name table, particles BEN/BOU/AIT/OULD/EL, consonant skeleton) | **BUILT** | `organize/normalize.py` |
| **Money ledger + 6 invariants (MPA-1)** | **BUILT** | `extensions/bank_match/ledger.py`, spec `docs/algorithm.md`. Per line allocated + unapplied = amount; an invoice is never paid twice or before it is issued; statement credits = allocated + unapplied. Checked on all 5 datasets in tests, shown on the dashboard, exported as `money_ledger.csv`. **It found a real bug** (future invoices), fixed under decision D-12 |
| Verification layers L0 source integrity, L1 schema, L2 business rules (partly), L3 reconciliation, L4 entity resolution | **BUILT for Bank Match** | L2 covers line-type and cheque rejection rules; the VAT and figures-vs-words rules are not built |
| L5 classifiers (beyond rules), L6 anomaly detection, L7 conformal sets, L9 drift / active learning | **NOT BUILT** | L7 = Platt calibration only |
| BI-ready: Power BI / Metabase / Excel read the tables | **PARTIAL** | Tables are plain SQLite with documented names; no BI tool was actually connected or tested |
| Per-company config, versioned (hash on every proposal) | **BUILT** | `config/company_demo.yaml` |
| **Business modular processing** (L1 modules → L2 processes → trace) | **BUILT** | `matchpay/runner.py`, `config/processes/bank_match.yaml`, `bounced_cheque_guard.yaml`; refactor verified to give identical results; trace shown on the dashboard |

---

## 4. Pillar 3 — Serve (extensions)

### 4.1 Bank Match — BUILT

Algorithm **MPA-1** (`docs/algorithm.md`):
1. **Line type:** customer payment / fee / cheque rejection / other debit (rules).
2. **Invoice-number rule first:** exact, explainable; checks the invoice is open, belongs to one customer and is dated on or before the payment.
3. **Which customer:** a local model. Top-12 candidates by token and consonant-skeleton similarity → 18 features (name similarities, coverage, truncation, initials, alias, lead over the next name, amount fit) → logistic regression → Platt calibration. Abstains below 0.20; review if the top two are within 0.10.
4. **Which invoices:** only inside that customer's open invoices: exact single invoice, else a unique subset-sum (≤ 6 invoices, integer centimes); several combinations, partial payment or overpayment → review.
5. **Route:** confident / review / unmatched / not a customer / event. **Nothing is auto-applied:** in the pilot a human approves every line (bulk approval only in the confident band, logged by name).
6. **Export:** `odoo_payments.csv` (approved lines only; layout to verify against each buyer's import template, decision F4), `matched_statement.csv` (audit file), `cheque_reversals.csv` (411/512), `money_ledger.csv`.

### 4.2 Bounced Cheque Guard — BUILT (inside the same pipeline)

Detects `REJET CHQ` lines, links them to the earlier deposit by cheque number, and proposes reversing the payment, re-opening the invoices and putting the customer on credit hold. On approval it is exported as journal lines. (The empty folder `extensions/bounced_cheque/` is a leftover; the logic lives in `bank_match/pipeline.py`.)

### 4.3 Other extensions

| Extension | Status |
|---|---|
| Short-Pay Resolver | **NOT BUILT** (Bank Match only flags `partial` / `overpayment` and sends them to review) |
| Supplier Statement Match, 3-Way Match, Cash Trail, Unpaid Radar, Credit Gate | **NOT BUILT** (roadmap) |

### 4.4 Results (SYNTHETIC data — `eval/results.md`, `eval/near_twin_C.md`)

Held-out set B: 400 payment lines, 80 customers never seen in training, 5 name-variant families never seen in training. Thresholds were chosen on set A only. All methods share everything except the "which customer" step.

| Lines **without** an invoice number (n = 280) | Confident coverage | Customer errors | 95% upper bound |
|---|---|---|---|
| Exact name | 33.6% | 0 / 94 | 3.1% |
| Fuzzy name | 46.1% | 1 / 129 | 3.6% |
| Fuzzy name + amount | 66.1% | 4 / 185 | 4.9% |
| **MatchPay model** | **72.9%** | **4 / 204** | **4.4%** |

- With an invoice number, the rule wins (96% confident, 0 errors), which is why it runs first.
- On a fresh set C the model made **0 errors in 204** confident lines without a reference.
- Three of the four set-B errors are "surname + initial" labels with a near-twin customer. A fix was tested on set C and **not adopted** by its pre-stated criterion; it ships as a config switch (decision D-13).
- **Limits:** synthetic only; the generator and the normalizer were written by the same author (an AI assistant). No real bank line has been tested yet.

---

## 5. The application (what a judge can click)

SvelteKit 3 / Svelte 5 single-page app in French, served by the local FastAPI on port 8000.

| Screen | What it does |
|---|---|
| Tableau de bord | 4-step progress, counters (receipts, confident, to review, bounced cheques), "who found what" (rule / model / combination), money equation with invariant check |
| Importer | 2 synthetic demo datasets (different bank formats) or upload of 3 CSVs; errors listed per row |
| Vérifier | Queue sorted by DA at stake × uncertainty; tabs; search; keyboard (J/K/A/R/C); evidence card (candidates, probability, signed reasons); correction editor (other customer, invoices, amounts checked against what is still open); mobile approval sheet |
| Exporter | 4 files, approved lines only where it matters |
| IA vs règles | The results table above, with the synthetic warning |
| Journal | Import checks, data tables, append-only audit (before/after of every correction) |

Type check: 0 errors, 0 warnings; official Svelte autofixer: no issues. Checked in light/dark mode and at phone width.

---

## 6. Engineering and packaging

| Item | Status |
|---|---|
| `make demo` (venv + npm ci + build + serve) | **BUILT**, verified on a fresh copy |
| `make docker` (multi-stage, non-root) | **BUILT**, image builds and serves |
| `make test` — 25 tests (normalizer, loader, rules, combinations, pipeline, bounced cheques, money invariants on every dataset, API flow, export, near-twin) | **BUILT**, all pass |
| `make all-eval` (regenerate data, retrain on A, evaluate on B) | **BUILT** |
| README (run, algorithm, results, limits, AI disclosure, no pre-event code) | **BUILT** |
| Decision log (D-01…D-15) | **BUILT** |
| Git history | **NOT DONE**: repo initialized, **no commit yet** |

---

## 7. Business artifacts (rubric map)

A missing artifact caps its line at 50%.

| Line | Artifact | Status |
|---|---|---|
| B1 Problem & evidence (tie-breaker #1) | Valid Problem Form, conversation log | **TEAM**: templates ready (`docs/business/valid-problem-form.md`, `conversation-log.md`, `outreach-kit.md`); **zero conversations recorded** |
| B2 Value & pricing | Offer one-pager | **BUILT** (price is a hypothesis: ~10k / ~15k DA/month) |
| B3 Market | Size + alternatives | **BUILT** (low case ≈ 0.49 B DA/yr, sourced inputs, labelled assumptions) |
| B4 GTM & pitch | Channel plan, calendar, real action screenshot, deck | Plan **BUILT**; screenshot **TEAM**; deck **BUILT** on the three pillars (13 slides, kit identity v2), bracketed evidence slots **TEAM** |
| B5 Business model | One-pager + expansion path | **BUILT** |
| B6 Lean + legal | Stack table + legal map | **BUILT** (legal rows unverified) |
| M1 Identity | Brand sheet + promo assets | Team kit v1 reviewed, **v2 written and applied** to the app and deck (`docs/business/visual-identity-v2.md`); fixed violet icon in `docs/brand/v2/`; promo carousel and video **NOT DONE** |
| M2 Messaging | Messaging sheet + audience-test note | Sheet **BUILT**; audience-test note **TEAM** |
| P1 Prototype (tie-breaker #2) | Repo + live demo + AI vs baselines | **BUILT**; backup recording **TEAM** |
| P2 Code | Modular repo, README | **BUILT** |
| P3 UX | Figma user flow | **BUILT** — https://www.figma.com/design/rPIqCMfAOmWpMr4Eln8R6H (user flow frame) |
| P4 UI | Figma screens desktop + mobile | **BUILT** — 6 desktop + 4 mobile frames as editable layers (same file); clickable prototype links not added |
| — | Mentor log | **TEAM** (template ready) |

---

## 8. Visual identity — review of the team kit (`matchpay-visual-identity-v1.zip`)

**Strengths:** the mark tells the product story (two arrows converge into a ring with a check = matched). The palette is distinctive (Midnight, Violet, Amber, Mist). The kit is complete: logos already outlined (no font install needed), PNGs at several sizes, brand sheet, deck templates, business card and email signature. The SVG files are clean (no scripts, no external links).

**Problems found (fixed in v2):**
1. **Violet app icon defect:** the top arrow is filled `#7C3AED` on a `#7C3AED` tile, so it disappears, and the light-violet arrows are faint (180/512/1024 px icons). Fix: the arrows go white/mist on the violet tile.
2. **Amber = "matched" fails as text on light backgrounds:** 1.96:1 on Mist, 2.15:1 on white (WCAG needs 4.5). Fine on Midnight (8.7:1). Fix: amber stays the fill of the mark and of "matched" icons; text uses a dark amber `#92400E` on `#FEF3C7` (6.4:1).
3. **Light violet text on Mist is 3.85:1:** only for the wordmark and large type; body links use Violet (5.2:1).
4. **No Arabic script:** Space Grotesk and Inter have no Arabic glyphs, and our labels and pitch use Arabic. Fix: pair them with Readex Pro (Arabic headings) and IBM Plex Sans Arabic (Arabic text) in the font stacks.
5. **No status colours beyond "matched":** the app needs review, rejected cheque, approved, unmatched. Fix: define them (violet = needs your action, red = bounced, midnight = approved by a person, grey = unmatched), always colour + icon + word.
6. **Language:** the deck cover tagline is English ("Every transfer, its customer."); the market is French/Arabic. Fix: French first (« Chaque virement, son client. »), English second.
7. **Housekeeping:** the business card and email signature hold placeholder details; "MatchPay" is a working name (trademark check before public use); "by Bizloop AI" endorsement lockups exist, so confirm the team wants that endorsement on stage.

My earlier internal "« = »" identity draft is **superseded** by the team kit.

---

## 9. What only the team can do (before the freeze)

1. Real conversations (≥ 3 at the gate, ≥ 5 for Strong), logged with quotes; Problem Form signed with the honest count.
2. One outreach screenshot + reply (with consent).
3. Fill the bracketed slots in the deck from those conversations.
4. Authorize Figma (`/mcp`) or build the Figma flow by hand from the app's screens.
5. Record the 2-minute backup demo from `make demo`.
6. Ask "commit": then the repo gets its first commit (plan target was Fri 10:00).

## 10. Recommended next technical steps (in order)

1. First git commit, then tag the demo state.
2. Odoo adapter on a local Odoo 17/18 container (pillar 1, "should", go/no-go Fri 18:00).
3. PDF statement extraction, if the first real samples are PDFs.
4. A 20–30 line real test with consent, labelled by an accountant outside the team.
5. Hand-written variant set by a team member (removes the same-author limitation).
