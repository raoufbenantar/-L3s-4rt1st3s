# MatchPay Rust backend

For review and scoring, see [`EVALUATION_CRITERIA.md`](EVALUATION_CRITERIA.md).

Complete local backend for the existing Svelte application. It implements the same product workflow as the Python reference: collect → organize → match → human review → export. Runtime matching uses the local `models/bank_match.json`; no external API or LLM is called. The enterprise platform (gate, connectors, catalog, process agent) can call two optional self-hosted LAN models configured in `config/platform.yaml`; both are off by default and every call has a deterministic fallback.

## Run

From the repository root:

```bash
make rust-demo                 # build web, then listen on http://127.0.0.1:8000
make rust-test                 # all Rust unit, parity and HTTP flow tests
make docker-rust               # equivalent self-contained Docker image
```

Or directly:

```bash
cd backend
MATCHPAY_ROOT=.. cargo run -p matchpay-server
```

Runtime configuration:

| Variable | Default | Purpose |
|---|---|---|
| `MATCHPAY_ROOT` | auto-detected | Directory containing `config/`, `models/`, `data/`, `eval/`, `web/build` |
| `MATCHPAY_DB` | `$MATCHPAY_ROOT/data/matchpay.db` | SQLite canonical store and append-only audit |
| `MATCHPAY_HOST` | `127.0.0.1` | Listen address (`0.0.0.0` in Docker) |
| `MATCHPAY_PORT` / `PORT` | `8000` | Listen port |
| `MATCHPAY_SCAN_ROOTS` | `config/sources.yaml` roots | Optional path-separator-separated source-folder override |
| `RUST_LOG` | `matchpay=info,tower_http=info` | Log filter |

## Crates

- `core`: canonical star-schema records, integer-centime money, Arabic/Latin normalization, company/process YAML.
- `collect`: CSV/Excel loaders, bank profiles, header-only discovery, admin allowlist and kill switch.
- `platform`: SQLite store, lineage, append-only audit, MPA-1 money ledger and invariants I1–I6.
- `automations`: reference rules, calibrated model inference, bounded invoice allocation, YAML process runner, bounced-cheque events and approved-only CSV exports.
- `server`: Axum API, review decisions, multipart upload, static SPA serving, the `ai_jobs` worker and the SSE job stream.
- `inference`: System 1 (`/v1/systemone`, typed choice/score/bool + p) and System 2 (OpenAI-compatible, `json_schema`) clients, confidence routing (≥ 0.85 accept, 0.50–0.85 escalate, < 0.50 human), circuit breaker, LRU cache, single-flight, warmup. Plain-HTTP LAN client (no TLS dependency on rustc 1.75).
- `ontology`: SCF accounts (Loi 07-11), canonical concepts with REA role and FR/AR/Darija synonyms, header classifier, KPI formulas, the static System 2 prompt prefix.
- `gate`: header-only probe of allowlisted folders and host:ports, fingerprints and schema signatures, classification, HMAC-signed manifest, profile synthesis with a zero-error dry run, lazy connector supervisor.
- `process_agent`: envelopes → OCEL 2.0 events, trace mining and clustering, friction/risk scoring, Format A/B reports, pipeline dry run through the runner, 14-day shadow comparison.

Dependencies flow downward: server → process_agent/gate → automations/collect/platform → inference/ontology → core.

## API

The routes are compatible with `web/src/lib/api.ts`:

- Health/config: `GET /api/health`, `/api/openapi.json`, `/api/datasets`, `/api/processes`, `/api/results`.
- Import: `POST /api/import`, `/api/import/demo/{demo|demo2}`.
- Collection: `GET /api/sources/state`, `/api/sources/scan`; `POST /api/sources/switch`, `/api/sources/approve`.
- Run/review: `POST /api/run`, `/api/lines/{id}/decision`, `/api/approve-bulk`; `GET /api/status`, `/api/summary`, `/api/lines`, `/api/lines/{id}`, `/api/customers`.
- Evidence: `GET /api/ledger`, `/api/audit`, `/api/quality`.
- Exports: `GET /api/export/{odoo_payments.csv|matched_statement.csv|cheque_reversals.csv|money_ledger.csv}`.
- Gate: `GET /api/gate/manifest`; `POST /api/gate/scan`, `/api/gate/approve`.
- Catalog: `GET /api/catalog`, `/api/catalog/{id}`, `/api/ontology`; `POST /api/catalog/{id}/remap`.
- Jobs: `GET /api/jobs`, `/api/jobs/{id}`, `/api/jobs/stream` (SSE), `/api/ai/status`.
- Process agent: `GET /api/processes/reports`; `POST /api/processes/mine`, `/api/processes/evaluate-shadow`, `/api/processes/{id}/activate` (`shadow` → `live` only after a clean 14-day shadow; `pause`, `reject`, `accept`).
- Telemetry (opt-in): `POST /api/telemetry/consent`, `/api/telemetry/events`.

Validation errors use the existing FastAPI-compatible `{detail: ...}` envelope. Multipart imports are limited to 50 MiB. Source discovery reads only allowlisted folders and full source files are read only after admin approval.

## Verification

```bash
cargo test --workspace
cargo test -p matchpay-automations --test pipeline
cargo test -p matchpay-server --test api_flow
```

`pipeline_demo.json` and `pipeline_demo2.json` are Python-oracle fixtures. The parity tests compare complete proposals, not just aggregate counts: line classifications, customers, allocations, methods, probabilities, candidates, evidence, reasons and flags.
