# Plan — MatchPay backend in Rust (Svelte front served by it)

Spec: the Python engine and API in this repo ARE the spec. Behaviour must be identical.
Reference sources (read the ones your task names, nothing else):
`matchpay/schema.py`, `matchpay/organize/normalize.py`, `matchpay/organize/store.py`,
`matchpay/collect/csv_loader.py`, `matchpay/collect/discovery.py`,
`matchpay/extensions/bank_match/{rules,combos,features,model,pipeline,ledger,export}.py`,
`matchpay/runner.py`, `matchpay/api.py`, `eval/common.py` (dataset loading),
`config/company_demo.yaml`, `config/processes/*.yaml`, `config/sources.yaml`.
Python venv: `/home/bvnks/kodikos/matchpay/.venv/bin/python` (run from repo root) — use it freely to
print reference values while porting.

## Global Constraints

- Toolchain is the system rustc/cargo **1.75** (no rustup). Use only the dependencies already in
  `backend/Cargo.toml` `[workspace.dependencies]`; `Cargo.lock` is pinned for 1.75 — never run a bare
  `cargo update`. If a new crate is truly unavoidable, add it pinned with `=x.y.z` and run
  `python3 backend/tools/pin_msrv.py` from `backend/`.
- Crate layout is fixed: `core` (domain types, money, normalizer, config), `collect` (pillar 1:
  profiles, CSV/Excel loaders, discovery), `platform` (pillar 2: SQLite store, audit, money ledger),
  `automations` (pillar 3: fuzzy, features, model, rules, combos, pipeline modules, runner, exports),
  `server` (axum HTTP API + static Svelte build). Dependencies only flow downward
  (server → automations → platform → collect/core; collect → core).
- **Parity is the acceptance bar.** Oracle fixtures: `backend/tests/fixtures/reference_{demo,demo2,dev_A,test_B,test_C}.json`
  (keys: `tokens`, `skeleton` per line_id; `features_first_60` {line_id: {customer_key: [18 floats]}};
  `proposals` [{line_id, customer_key, band, method, confidence (6 dp), flags, allocations [[invoice_no, centimes]]}];
  `ledger_ok`). Required: identical tokens/skeletons, features within 1e-9, proposals identical in
  every field (same order) with confidence within 1e-6, identical `ledger_ok`.
- Money is integer centimes (`i64`) everywhere inside the engine; DA floats only at the JSON edge,
  exactly as `api.py` formats them.
- Fuzzy scorers must follow `backend/tools/fuzzy_spec.py` exactly (it is verified identical to
  rapidfuzz on 40,800 pairs): `token_set_ratio`, `partial_ratio`, `jaro_winkler`; string lengths and
  indices are in Unicode scalar values (Python `str` semantics), not bytes. `process.extract` order =
  score desc, ties by original index asc.
- Model inference reads `models/bank_match.json` (format documented in `eval/export_model.py`).
- No network calls at runtime. No Python at runtime.
- Senior-quality Rust: small focused modules, one responsibility per file, `thiserror` error enums in
  library crates, `anyhow` only in `server`, no `unwrap()`/`expect()` in library code paths outside
  tests and provably-infallible statics (regex literals), doc comment at the top of every module,
  `cargo test --workspace` and `cargo build --release` green with zero warnings.
- Work from `/home/bvnks/kodikos/matchpay/backend`. Commit on the current branch with a clear message
  ending in `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never push.

## Task 1: core — domain types, money, normalizer, config

Files: `crates/core/src/{lib.rs, domain.rs, money.rs, normalize.rs, config.rs, error.rs}`.
- `domain.rs`: port `matchpay/schema.py` (Customer, Invoice, BankLine, Allocation, Match, …) with
  serde derives; field names identical to Python so JSON matches.
- `money.rs`: centimes helpers (parse DA strings as the loaders do, format to DA float for JSON).
- `normalize.rs`: exact port of `matchpay/organize/normalize.py` — every public function
  (`tokens`, `clean`, `skeleton`, `skeleton_token`, `name_key`, invoice-ref and cheque-no extraction,
  all tables: Arabic diacritics/ortho map, letter table, `_AR_WORDS`, NOISE_TOKENS, GIVEN_NAME_CANON,
  particle joining, A KADER rule). Unicode normalization as Python does it.
- `config.rs`: load `config/company_demo.yaml` and `config/processes/*.yaml` into typed structs, plus
  the config version string the Python computes (see `pipeline.load_config`).
- Tests: unit tests with ≥25 label examples (Latin, Arabic, mixed, refs, cheque numbers) whose
  expected outputs you print from the Python normalizer — the full-dataset parity check comes in Task 2.

## Task 2: collect — bank profiles, loaders, discovery

Files: `crates/collect/src/{lib.rs, profile.rs, csv_loader.rs, excel.rs, discovery.rs, error.rs}`.
- Port `csv_loader.py` exactly: profiles `generic_csv` and `semicolon_fr` (Windows-1256 via
  `encoding_rs`), `file_hash = sha256(raw)[:16]` hex, `line_id = sha256(f"{file_hash}:{pos}")[:12]`,
  warnings, customers and invoices loaders.
- Port `discovery.py`: allowlist from `config/sources.yaml` with `enabled` flag, header
  classification, xlsx via `calamine`, `read_approved` checks allowlist, runtime kill switch.
- A `load_dataset(root, name)` equivalent of `eval/common.load_dataset`.
- Integration test `crates/collect/tests/parity_normalize.rs`: for all 5 datasets, loaded line_ids
  equal the fixture's `tokens` keys, and for every line `tokens`/`skeleton` equal the fixture.

## Task 3: automations — fuzzy, customer index, features, model

Files: `crates/automations/src/{lib.rs, fuzzy.rs, bank_match/mod.rs, bank_match/index.rs, bank_match/features.rs, bank_match/model.rs}`.
- `fuzzy.rs` per `backend/tools/fuzzy_spec.py` (+ unit tests incl. Arabic/accents).
- Port `features.py` (CustomerIndex, candidate generation k/score threshold, `line_feature_rows`,
  the 18 FEATURES in order) and `model.py` inference from `models/bank_match.json` (fold average of
  Platt-calibrated LR, explainer contributions).
- Integration test: `features_first_60` parity (≤1e-9) on all 5 fixtures, and model probabilities on
  those vectors equal a Python-printed sample within 1e-12.

## Task 4: platform — money ledger, SQLite store, audit

Files: `crates/platform/src/{lib.rs, ledger.rs, store.rs, audit.rs, error.rs}`.
- Port `ledger.py` (invariants I1–I6, ledger rows, `detail` output) and `organize/store.py`
  (tables dim_customer, fact_invoice, fact_bank_line, fact_payment_match, meta_lineage, audit_log)
  with `rusqlite`. Audit entries `{at, actor, action, object, detail}`.
- Unit tests for each invariant (a passing and a violating case) and a store round-trip.

## Task 5: automations — rules, combos, pipeline modules, runner, exports

Files: `crates/automations/src/bank_match/{rules.rs, combos.rs, pipeline.rs, cheque.rs, export.rs}`, `crates/automations/src/runner.rs`.
- Port `rules.py`, `combos.py` (subset-sum ≤6 on centimes, uniqueness), `pipeline.py` (modules
  classify_line, match_rules, score_model, match_combo, route_non_customer, detect_cheque_events;
  ModelIdentifier with margin/min_p/k/near_twin_review), `runner.py` (process YAMLs, trace,
  verify_ledger via platform), `export.py` (the 4 CSVs, BOM UTF-8, same columns/format).
- Integration test `crates/automations/tests/parity_proposals.rs`: run on all 5 datasets; proposals
  identical to fixture (all fields, order; confidence ≤1e-6) and `ledger_ok` identical. Print a
  per-set summary. Any residual mismatch must be diagnosed to root cause and fixed, not tolerated.

## Task 6: server — HTTP API with full parity, static Svelte

Files: `crates/server/src/{main.rs, state.rs, error.rs, views.rs, routes/{mod.rs, health.rs, sources.rs, import.rs, run.rs, lines.rs, decisions.rs, exports.rs, insights.rs}}`.
- Reproduce every endpoint of `matchpay/api.py` (paths, query params, status codes, JSON shapes,
  sorting, 422 `{detail:{message,problems}}`, 423 when discovery disabled, multipart import,
  `/api/results` from `eval/results.json`). Workspace state behind `tokio::sync::RwLock`/`std` lock.
- Serve `web/build` (`/_app` static, SPA fallback `200.html`). Bind `127.0.0.1:8000` by default;
  `MATCHPAY_ADDR`, `MATCHPAY_ROOT` env overrides. Graceful shutdown on Ctrl-C.
- Parity harness `backend/tools/api_parity.py`: starts Python API (uvicorn, port 8001) and the Rust
  binary (port 8002), replays the same scripted session on both (health, datasets, import demo,
  run, summary, lines with filters, line detail, customers search, each decision action incl. a 422,
  bulk approve, all 4 exports, ledger, audit, quality, status, results, sources state/switch/scan),
  and diffs responses ignoring timestamps/durations. Must report zero diffs.

## Task 7: wiring — Makefile, Docker, docs

- `Makefile`: `make build` (web + `cargo build --release`), `make run` (Rust binary serving web),
  `make test` (cargo test + pytest), `make parity`. Keep Python targets for offline train/eval.
- `Dockerfile`: multi-stage — node build of `web/`, `rust:1.75` build, slim runtime with the binary,
  `config/`, `models/bank_match.json`, `web/build`, demo `data/`. No Python in the runtime image.
- `README.md` + `docs/report.md` architecture section: the 5 crates mapped to the 3 pillars, and that
  Python is offline-only (generate/train/eval/export). `backend/README.md` for the workspace.
