# MatchPay backend evaluation criteria

## Purpose

Evaluate the backend as a local, human-in-the-loop financial matching system. The review should weigh correctness, maintainability, security, and reproducibility—not the number of endpoints or lines of code.

All included bank statements, customers, and invoices are **SYNTHETIC**. Model results in `eval/results.json` describe the frozen synthetic evaluation set; they are not evidence of performance on a real Algerian bank or ERP.

## Mandatory acceptance gates

Any failed gate blocks acceptance regardless of the numeric score.

- `cargo test --workspace` passes.
- `cargo clippy --workspace --all-targets -- -D warnings` passes.
- `cargo fmt --all -- --check` passes.
- Every proposal remains `proposed` until a human approves, changes, or rejects it.
- Invoice allocations cannot exceed the original residual or the payment amount.
- Source collection reads only allowlisted folders; full reads require admin approval.
- Runtime matching performs no external API or LLM calls.
- The Docker image starts as a non-root user and can create/write its SQLite database.

## Weighted rubric (100 points)

Score each row from 0 to 5: **0 missing · 1 weak · 2 partial · 3 adequate · 4 strong · 5 excellent**. The row score is `weight × rating / 5`.

| Area | Weight | What to inspect | Evidence in this bundle |
|---|---:|---|---|
| Correctness and reference parity | 25 | Line classification, customer selection, invoice allocation, cheque reversal, JSON compatibility | `backend/crates/automations/tests/pipeline.rs`; Python-oracle fixtures in `backend/tests/fixtures/` |
| Architecture and readability | 20 | Separation of domain, collection, storage, automation, and transport; small focused modules; clear public APIs; standard formatting | Five crates under `backend/crates/`; `bank_match/pipeline/` and `server/src/api/` |
| Reliability and error handling | 15 | Typed errors, input validation, stable status codes, transaction behavior, money invariants I1–I6 | `server/src/error.rs`, `server/src/workspace.rs`, `platform/src/ledger.rs`, `store.rs` |
| Test quality | 15 | Unit, integration, parity, negative, HTTP, and invariant tests; assertions on behavior rather than implementation | `backend/crates/*/tests/`, `server/tests/api_flow.rs` |
| Security and data governance | 10 | Allowlist enforcement, approved reads, upload limit, no unsafe code, no external runtime calls, non-root deployment | `collect/src/discovery.rs`, `server/src/api/`, crate-level `#![forbid(unsafe_code)]`, `Dockerfile.rust` |
| API and product workflow | 10 | Import → run → review/correct → approve → export; candidate evidence; audit and lineage; four export formats | `server/src/api/review.rs`, `decisions.rs`, `automations/src/bank_match/export.rs` |
| Operational readiness | 5 | Environment-based configuration, logging, documented startup, reproducible Docker build | `server/src/main.rs`, `backend/README.md`, `Dockerfile.rust` |
| **Total** | **100** | | |

### Suggested interpretation

- **90–100:** acceptance-ready; only low-risk follow-ups.
- **80–89:** sound implementation; address identified gaps before production data.
- **70–79:** prototype-quality; another correctness/security review is required.
- **Below 70:** not ready for evaluation as a production backend.

## Review procedure

### 1. Static checks

From the unpacked bundle root:

```bash
cd backend
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected baseline: **126 tests passed, zero failed**, `cargo fmt --all -- --check` clean, and `cargo clippy --workspace --all-targets -- -D warnings` clean (2026-12-04, enterprise platform crates included; fmt and clippy run with the official Rust 1.75.0 toolchain).

### 2. Inspect the important boundaries

- `backend/crates/automations/src/bank_match/pipeline/identifier.rs`: confidence, abstention, and candidate evidence.
- `backend/crates/automations/src/bank_match/pipeline/engine.rs`: residual consumption and proposal ordering.
- `backend/crates/platform/src/ledger.rs`: invoice/payment conservation and reversal semantics.
- `backend/crates/server/src/decisions.rs`: human-only approval and correction limits.
- `backend/crates/collect/src/discovery.rs`: allowlist and approved-read enforcement.

### 3. Run the API

```bash
cd backend
MATCHPAY_ROOT=.. MATCHPAY_DB=/tmp/matchpay-evaluation.db cargo run -p matchpay-server
```

In another terminal:

```bash
curl http://127.0.0.1:8000/api/health
curl -X POST http://127.0.0.1:8000/api/import/demo/demo2
curl -X POST -H 'content-type: application/json' \
  -d '{"user":"comptable"}' http://127.0.0.1:8000/api/run
curl 'http://127.0.0.1:8000/api/lines?band=review'
curl 'http://127.0.0.1:8000/api/ledger?detail=true'
```

Expected demo behavior: `demo2` imports with profile `semicolon_fr`; the summary reports **400 customer payments**. Review and event counts depend on the frozen dataset and are deterministic.

### 4. Optional container check

```bash
docker build -f Dockerfile.rust -t matchpay-backend-evaluation .
docker run --rm -p 8000:8000 matchpay-backend-evaluation
```

The container must serve `/api/health`, the built SPA at `/`, and accept demo imports as the non-root `matchpay` user.

## Scope limits reviewers must not convert into product claims

- Real bank statement formats and ERP import templates still require customer samples and written consent.
- Synthetic model parity is not proof of real-world precision or superiority over an accountant.
- Auto-apply is not implemented; it is a future option only after sufficient reviewed real cases.
- Legal compliance is not claimed. On-premise processing and auditability are implementation properties, not legal certification.
- PDF/OCR, Odoo XML-RPC, Short-Pay Resolver, Supplier Statement Match, and 3-Way Match remain outside this backend's implemented scope.

## Reviewer scorecard

| Area | Rating (0–5) | Weighted result | Findings / required changes |
|---|---:|---:|---|
| Correctness and reference parity | | | |
| Architecture and readability | | | |
| Reliability and error handling | | | |
| Test quality | | | |
| Security and data governance | | | |
| API and product workflow | | | |
| Operational readiness | | | |
| **Total / 100** | | | |
