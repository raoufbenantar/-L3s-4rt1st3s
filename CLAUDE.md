# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

MatchPay (Kodikos 3.0 hackathon, Pool 2 Data & BI) matches each incoming bank credit of an Algerian B2B wholesaler to a customer and invoice(s). A human approves every proposal, and the approved lines are exported for the ERP (Odoo CSV). It runs fully locally: **no external API, no cloud LLM, no cloud OCR at runtime.** Bank Match uses only a local scikit-learn logistic regression with Platt calibration. The Rust-only enterprise platform may call two optional self-hosted LAN models, which are off by default (see below). All data in the repo is **SYNTHETIC**. The UI and user-facing strings are in French.

There are two backends with the same HTTP API, and both serve the same SvelteKit SPA from `web/build`:
- **Python reference** (`matchpay/`, FastAPI): this is the spec.
- **Rust port** (`backend/`, Axum, 5 crates): its behaviour must stay identical to the Python one (see "Parity" below).

## Commands

Run these from the repo root. The Makefile creates `.venv` itself.

```bash
make demo            # venv + npm ci + web build + Python API on :8000
make serve           # Python API only (web/build must already exist)
make test            # pytest suite (uses a throwaway MATCHPAY_DB)
make eval            # re-evaluate on held-out set B -> eval/results.md
make all-eval        # regenerate all datasets, retrain on set A, re-evaluate
make rust-demo       # build web, run Rust server on :8000
make rust-test       # cargo test --workspace
make docker / make docker-rust
```

Single Python test:
```bash
MATCHPAY_DB=$(mktemp -d)/t.db .venv/bin/python -m pytest -q tests/test_matchpay.py::test_runner_executes_processes_module_by_module
```

Rust (from `backend/`). These are the acceptance gates in `backend/EVALUATION_CRITERIA.md`. The system has no rustfmt or clippy; use the official 1.75.0 toolchain tarball (static.rust-lang.org/dist/rust-1.75.0-x86_64-unknown-linux-gnu.tar.xz) with `--components=rustc,cargo,rust-std-x86_64-unknown-linux-gnu,rustfmt-preview,clippy-preview` installed under a scratch prefix:
```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p matchpay-automations --test pipeline      # Python-oracle parity
cargo test -p matchpay-server --test api_flow           # HTTP flow
MATCHPAY_ROOT=.. cargo run -p matchpay-server
```

Web (from `web/`): `npm run dev` (Vite proxies `/api` to `127.0.0.1:8000`, so start a backend first), `npm run build`, `npm run check` (svelte-check).

Eval and tooling scripts are modules and run from the repo root: `.venv/bin/python -m eval.<generate|train|evaluate|export_model|export_reference|make_inbox>`.

## Architecture

**Three layers / pillars**, mirrored in both backends:
1. **Collect** (`matchpay/collect/`, `backend/crates/collect`): bank-statement profiles (`profiles/*.yaml`, detected from the header, e.g. `generic_csv` and `semicolon_fr` in Windows-1256), the CSV/Excel loaders (a file with any bad row is rejected whole), and folder discovery. Discovery scans only the roots allowlisted in `config/sources.yaml` (or `MATCHPAY_SCAN_ROOTS`), classifies files from their header only, and reads nothing in full until the admin approves. `enabled: false` is the kill switch.
2. **Organize / platform** (`matchpay/organize/`, `crates/platform`): Arabic↔Latin name normalizer (consonant skeleton, transliteration), SQLite star schema (`dim_customer`, `fact_invoice`, `fact_bank_line`, `fact_payment_match`, `meta_lineage`, `audit_log`), and the append-only audit log. The MPA-1 money ledger is in `extensions/bank_match/ledger.py` in Python and `platform/src/ledger.rs` in Rust.
3. **Serve / automations** (`matchpay/extensions/bank_match/`, `crates/automations`): rules, features, model, combos, pipeline, export.

**Modular processing.** A business process is a YAML list of module names in `config/processes/*.yaml`. Each module is a method on the `BankMatch` engine with the contract `module(lines, results) -> summary`, and `BankMatch.MODULES` lists the allowed modules. `matchpay/runner.py` (and `automations/src/runner.rs`) runs the processes listed in `config/company_demo.yaml: processes` in order on a shared results dict, enforces `after:` dependencies, then always appends the `verify_ledger` platform step. It returns a per-module trace. Bounced Cheque Guard is just another process (`detect_cheque_events`, `after: bank_match`). To add a process, you write YAML that reuses modules; a new module also needs a `BankMatch` method in both backends.

**Bank Match pipeline order matters:** `classify_line` → `match_rules` (an open invoice number in the label wins, and the model is skipped) → `score_model` (which customer: pairwise features → LR → Platt; abstains below `min_probability`; top-2 within `margin_top2` goes to review) → `match_combo` (which invoices: exact single match or subset-sum on integer centimes, ≤ 6 invoices, invoices dated before the payment, **only within the chosen customer's open invoices**; more than one valid combination, partial payments and overpayments go to review) → `route_non_customer`.

**Invariants that must never break:**
- Money is integer centimes everywhere inside the engine. Values become DA floats only at the JSON edge.
- MPA-1 ledger: per line, allocated + unapplied = amount. Per invoice, committed + reserved ≤ owed, never paid twice, never allocated before the invoice is issued. Per statement, credits = allocated + unapplied. It is checked on every run.
- Every proposal stays `proposed` until a human approves, changes or rejects it (`pilot.auto_apply: false`). "Confident" is a sort order, not auto-apply.
- Every proposal records its method, confidence, reasons, the hash of `config/company_demo.yaml`, and its source file and row. Decisions and exports go to the append-only audit log.

**Model.** It is trained offline in Python on set A (`eval/train.py` → `models/bank_match.joblib`). For Rust, it is exported to plain JSON with `python -m eval.export_model` → `models/bank_match.json` (5 calibration folds of scaler + LR + Platt, plus an explainer LR for evidence). Thresholds chosen on set A are stored with the model. Datasets: `data/dev_A` (train), `data/test_B` (held-out eval, 80 customers disjoint from A), `data/test_C` (fresh set for decision D-13), and `data/demo` and `data/demo2` (UI demos). `eval/test_design.yaml` is frozen.

**Web** (`web/`): SvelteKit + Svelte 5 runes, built as a static SPA with `adapter-static` and the `200.html` fallback. `web/src/lib/api.ts` is the typed client and the contract that both backends must satisfy. Routes: import, review (keys J/K/A/R), results, audit, export.

## Parity (Rust ↔ Python)

- The Python code is the spec. If you change matching behaviour in Python, regenerate the oracle fixtures with `.venv/bin/python -m eval.export_reference` → `backend/tests/fixtures/reference_*.json`, then make the Rust tests pass. Required: identical tokens and skeletons, features within 1e-9, proposals identical in every field and in the same order, confidence within 1e-6.
- The fuzzy scorers (`token_set_ratio`, `partial_ratio`, `jaro_winkler`) must follow `backend/tools/fuzzy_spec.py` exactly. String lengths and indices are in Unicode scalar values (Python `str` semantics), not bytes.
- Plan and constraints for the port: `docs/plans/rust-backend.md`.

## Enterprise platform (Rust only)

Spec and status: `docs/plans/enterprise-platform.md`. There are four more crates: `inference`, `ontology`, `gate` and `process_agent`. `collect` also gains `connector/` (the `Connector` trait, tabular/log/SQLite/Odoo/telemetry, Drain and the PII scrubber), and `platform` gains `enterprise.rs` (the `PlatformRepository` trait and its tables).
- Settings live in `config/platform.yaml`. **Never put them in `company_demo.yaml`**: its hash is the `config_version` stamped on every proposal, and Python parses it too. A missing file means the defaults, with both AI tiers off.
- System 1 and System 2 are never on the Bank Match path, never write to the DB, and every call has a deterministic fallback (`decide_or`, `deterministic` reports). System 2 runs only from the `ai_jobs` worker (`server/src/jobs.rs`), never in a request handler.
- Confidence routing is `p ≥ 0.85` accept, `0.50 ≤ p < 0.85` escalation job, and below that human review (`inference::route`).
- Nothing is ingested before an admin approves a source (`/api/gate/approve` → `ConnectorSupervisor`). The kill switch (`/api/sources/switch`) stops all connectors.
- Generated profiles and pipelines, and the manifest key, are written under `data/generated/` (gitignored), never to `config/processes/` or `collect/profiles/`. Format A pipelines may only use the existing L1 `MODULES` with `human_step: approve`, must pass `validate::dry_run`, and go live only after a clean 14-day shadow.
- The web pages `/catalog`, `/processes` and the gate panel on `/import` call routes the Python backend does not have. `api.ts` `optional()` turns a 404 into `null`, and the page shows `RustOnly`.
- Tests that touch the server use `matchpay_server::app_with(root, db, platform_cfg)` with generated paths in a temp dir.

## Rust constraints

- The toolchain is the system **rustc/cargo 1.75** (no rustup). `Cargo.lock` is pinned for 1.75, so **never run a bare `cargo update`**. Use only the dependencies in `[workspace.dependencies]`. If a new crate is unavoidable, pin it with `=x.y.z` and run `python3 tools/pin_msrv.py` from `backend/`.
- Crate dependencies flow downward only: server → automations → platform → collect → core.
- Every crate has `#![forbid(unsafe_code)]`. Library crates use `thiserror` errors, and `anyhow` is used only in `server`. No `unwrap()`/`expect()` in library code paths outside tests. Each module starts with a doc comment.
- Runtime env: `MATCHPAY_ROOT`, `MATCHPAY_DB`, `MATCHPAY_HOST`, `MATCHPAY_PORT`, `MATCHPAY_SCAN_ROOTS`, `RUST_LOG`. Python uses `MATCHPAY_DB` and `MATCHPAY_SCAN_ROOTS`.

## Repo conventions

- Design decisions go in `docs/decision-log.md` (D-xx). Claims about accuracy must match `eval/results.md`; the README deliberately avoids overclaiming.
- Never commit prospect samples (`private/`, `samples/` are gitignored).
