# MatchPay — context for AI-assisted code reviewers

This file orients review agents; it is not evidence by itself. Start with `README.md` (run steps, jury exploration, architecture and test map), then inspect the linked implementation and execute focused tests. Keep built behavior separate from roadmap items and never upgrade synthetic evaluation into a real-customer claim.

## Criteria → implementation → verification

| Review criterion | Implementation to inspect | Evidence to run/read |
|---|---|---|
| Collect: messy files with controlled ingestion | `backend/crates/collect/src/discovery.rs`, `csv_loader.rs`, `sources.rs`; Python reference `matchpay/collect/` | `cargo test --manifest-path backend/Cargo.toml -p matchpay-collect`; `eval/vps/PROOF.md` |
| Organize: canonical, traceable financial data | `backend/crates/platform/src/`, `matchpay/organize/`; UI `web/src/routes/audit/` | `cargo test --manifest-path backend/Cargo.toml -p matchpay-platform`; `/api/bi/tables`, `/api/audit` |
| Serve: hybrid matching and useful automation | `backend/crates/automations/src/bank_match/`; Python reference `matchpay/extensions/bank_match/` | `cargo test --manifest-path backend/Cargo.toml -p matchpay-automations --test pipeline`; `/api/demo/proof` |
| Money/data correctness | `backend/crates/core/src/money.rs`, `backend/crates/platform/src/ledger.rs`, `docs/algorithm.md` | `cargo test --manifest-path backend/Cargo.toml -p matchpay-platform --test ledger_invariants`; `/api/ledger` |
| Responsible AI and ambiguity handling | `backend/crates/automations/src/bank_match/pipeline/identifier.rs`, `combos.rs`, `config/company_demo.yaml` | `eval/results.md` §§5–7; review API flow tests |
| Human-controlled decisions and exports | `backend/crates/server/src/decisions.rs`, `api/review.rs`, `api/evidence.rs` | `cargo test --manifest-path backend/Cargo.toml -p matchpay-server --test api_flow`; approved-only ERP export |
| UX and explainability | `web/src/routes/review/`, `web/src/lib/components/DemoGuide.svelte`, `ProofPanel.svelte`, `VpsOperationPanel.svelte` | `cd web && npm run check`; manual route in README |
| Evaluation discipline | `eval/test_design.yaml`, `evaluate.py`, `metrics.py`, `near_twin_C.md` | `make eval`; disjoint customers/families and every confident error are reported |
| Process safety and modularity | `config/processes/`, `matchpay/runner.py`, `backend/crates/process_agent/src/shadow.rs` | runner tests and `backend/crates/process_agent/tests/agent_flow.rs` |
| Deployment/reproducibility | `run.sh`, `Dockerfile.rust`, `scripts/package_jury.py`, `scripts/smoke_jury.py` | `make jury`; extract ZIP and run `python3 scripts/smoke_jury.py` |

## Non-negotiable reading context

* All repository and VPS-replay data are **synthetic**. `eval/vps/` proves a recorded external-server test, not production accuracy.
* Bank Match uses a local calibrated model. Optional LAN inference is off in `config/platform.yaml` and is not part of Bank Match.
* Every match is a proposal until human approval. `confident` is a review band, not autonomous posting.
* Money is stored as signed integer centimes. Ledger invariants I1–I6 are specified in `docs/algorithm.md`.
* Rust and Python are two implementations with parity fixtures; neither is merely a wrapper around the other.
* PDF/OCR extraction, direct Odoo XML-RPC, production authentication, legal validation and real-customer ROI are not built/proven.
* `JURY CRITERION` comments are navigation aids. Validate their claims against code, tests and runtime output rather than quoting them as proof.

## Fast validation

```bash
make test
make rust-test
cd web && npm run check
make jury
# After extracting the ZIP:
python3 scripts/smoke_jury.py
```
