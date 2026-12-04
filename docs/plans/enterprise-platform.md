# Enterprise platform plan (def_plan.md + business_intelligence_knowledge.md, condensed)

The user supplied the source documents on 2026-12-04 and asked for a full implementation. This file
restates every requirement in condensed form and tracks its status. The BI knowledge base is encoded
as data in `backend/crates/ontology` (SCF classes, REA, KPI formulas, references).

## Thesis: System 0 / 1 / 2

| Tier | Runtime | Does | Never |
|---|---|---|---|
| System 0 | Rust | i64 centimes, MPA-1 I1–I6, allowlist + kill switch, SHA-256 dedup, exact rules, subset-sum ≤ 6, event correlation, YAML dry-run validation, **all DB writes** | — |
| System 1 | LAN `/v1/systemone` (typed Choice/Score/Bool + p) | header fingerprinting, record→table classification, friction tags, risk score | free text; DB writes |
| System 2 | LAN Qwen3-30B-A3B-Thinking (OpenAI-compatible) | async via `ai_jobs`: YAML profile synthesis, escalations, Format A/B reports | sync HTTP path, per-row path, ledger/ERP writes |

The confidence route is `p ≥ 0.85` accept, `0.50 ≤ p < 0.85` escalate to System 2 (ai_jobs), and `p < 0.50` human review.
Bank Match keeps `models/bank_match.json` (CPU) and **never** calls System 1 or 2.

## Requirements → status

Legend: ✅ built and tested here · 🧪 built, tested only against mocks/fixtures · ⛔ not buildable in this environment (reason given)

### Phase 1: Inference and Gate
- 🧪 `crates/inference`: System 1 client (`decide`, `warmup()` at boot, 3 s timeout, 16-permit semaphore, LRU memo cache keyed by SHA-256 of question and input, in-flight de-duplication, `decide_many` in chunks of `max_batch`). The 25 ms coalescing window is not built: the wire contract has no batch endpoint, so items are de-duplicated and run concurrently instead. System 2 client (chat completions, `json_schema` response format, `reasoning_content` → thinking trace, `</think>` stripping, max_tokens 8192, temp 0.6/top_p 0.95/top_k 20), circuit breaker (open → deterministic fallback), `DecisionRoute`.
- ✅ `crates/gate`: read-only probe of allowlisted folders and allowlisted host:ports (Odoo 8069, PG 5432, MSSQL 1433, SMB 445), header-only fingerprint (CSV/logs ≤ 2 KB / 10 rows; XLSX via calamine reads the first rows, not a byte window), schema signature, System 1 classification with a rule fallback, signed `DiscoveryManifest` (HMAC-SHA256), per-source admin approval, lazy `ConnectorSupervisor` (tokio tasks only for approved sources), System 2 profile synthesis with a YAML dry-run on ≤ 30 anonymized rows (0 errors required).
- ✅ Svelte `/sources` extended with the gate manifest and per-source approval.

### Phase 2: Connector mesh
- ✅ The `Connector` trait (`kind`, `probe`, `describe_schema`, `poll_batch` with cursor, `health`), `RawRecordEnvelope` (SHA-256 content hash, cursor_ref), and incremental cursors.
- ✅ `tabular_fs` (CSV/TXT/XLSX).
- ✅ `log_tailer` (byte-offset cursor, Drain template mining, PII scrubber).
- ✅ `sqlite_journal` (read-only, by rowid).
- 🧪 `odoo_jsonrpc` (read-only `search_read`, tested against a mock).
- ✅ `telemetry` (consent-gated, app-allowlisted ingestion only).
- ⛔ PostgreSQL/MSSQL drivers (sqlx/tiberius/tokio-postgres need rustc > 1.75); `PlatformStore` is SQLite WAL only.
- ⛔ `pdf_local` OCR (ort/pdfium native libraries); PDFs are still detected and listed.
- ⛔ SMB/NFS client: mount the share and allowlist the mount path instead.
- ⛔ `matchpay-edge` mTLS push binary (rustls stack needs a newer rustc).
- ⛔ DuckDB/Polars accelerator.

### Phase 3: Semantic BI ontology
- ✅ `crates/ontology`: SCF classes 1–7 and key accounts (10, 16, 21, 30, 31, 35, 401, 411, 43, 44, 511, 512, 53, 60–63, 66, 70, 76), FR/AR/Darija synonyms, REA (resource/event/agent) → dim/fact, canonical tables + required fields, KPI formulas (unapplied cash ratio, DSO, confident rate, rework ratio, flow efficiency, 3-way variance, lineage completeness), references.
- ✅ Tables: `bi_ontology_concepts`, `raw_record_envelopes` (content_hash UNIQUE), `schema_mapping_cache`, `dim_entity_crosswalk` (insert-only), `ocel_event`/`ocel_object`/`ocel_event_object` (OCEL 2.0), `process_events`, `ai_jobs`, `process_optimization_reports`, plus a 30-day TTL purge of verified envelopes.
- ✅ Record classification: exact signature → cache; otherwise System 1 (rule fallback) → route; escalation → ai_jobs.
- ✅ Svelte `/catalog` (sources, mappings, confidence, remap).
- ⛔ The "≥ 90 % on real anonymized datasets" exit gate needs real company data.

### Phase 4: Process agent
- ✅ OCEL-aware trace reconstruction (actor_role + entity/amount, 15-min window), clusters, runs/month, median and variance of duration, exception rate, rolling 30–90-day window, recorded vs effective time.
- 🧪 Friction class (Choice) and consequence risk (Score) via System 1, with a deterministic fallback.
- 🧪 Format A/B synthesis via System 2 (constrained JSON) with a deterministic fallback, a Format A dry-run through `matchpay-automations::runner` on a cloned dataset (read-only), retry once with the error, then downgrade (`dry_run_passed = false`).
- ✅ Activation requires an admin, writes to `data/processes/` (never `config/processes/`), and starts in shadow mode for 14 days. It unlocks only at 0 divergence and 0 invariant violations.
- ✅ Svelte `/processes`.
- ⛔ Real-workflow exit gates (5+ real workflows) need real data.
- ⛔ Workstation tray agent (only the consent-gated ingestion endpoint exists).

### API
- `GET /api/gate/manifest`, `POST /api/gate/approve`
- `GET /api/jobs`, `GET /api/jobs/stream` (SSE)
- `GET /api/catalog`, `POST /api/catalog/{id}/remap`
- `GET /api/processes/reports`, `POST /api/processes/{id}/activate`, `POST /api/processes/mine`
- `POST /api/telemetry/consent`, `POST /api/telemetry/events`
- `GET /api/ontology`, `GET /api/ai/status`

## Verification (2026-12-04)
- `cargo test --workspace`: 126 passed (baseline was 66). `make test` (Python): 30 passed. `npm run check`: 0 errors; `npm run build` OK.
- Smoke test of the real binary: the demo inbox scanned in about 0.1 s (8 sources), approval started the connector, and 80 records plus 80 crosswalk links were staged.
- `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings`: clean (official Rust 1.75.0 toolchain).
- No real LAN models were available, so the AI tiers were tested against mock servers only.
- Python change: unknown `/api/*` paths now return a JSON 404 instead of the SPA page, so the UI can detect Rust-only features.

## Guardrails
- AI tiers are configured in `config/platform.yaml`, off by default. `config/company_demo.yaml` is untouched, so its hash and `config_version` are unchanged.
- System 2 emits only declarative YAML/JSON. Rust parses and validates it and is the only interpreter.
- Runtime-generated profiles and pipelines go under `data/` (gitignored). They are never written to the repo's source config.
- The PII scrubber runs before any envelope is stored. No keystroke capture, ever.
