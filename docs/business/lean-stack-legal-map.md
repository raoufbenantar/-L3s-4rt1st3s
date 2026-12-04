# B6 — Lean stack (build vs buy) and one-page legal map

## Lean stack (what is actually in the repo)

| Part | Choice | Why |
|---|---|---|
| Matching core | Python, rapidfuzz, scikit-learn (logistic regression + Platt calibration), numpy/scipy | Open source, fast on CPU, explainable |
| Invoice search | Own bounded subset-sum on integer centimes (≤ 6 invoices, within one customer) | Exact, ~50 lines, no solver dependency |
| API | FastAPI + uvicorn | Small, typed; OpenAPI schema at `/api/openapi.json` (Swagger UI disabled: it loads from a CDN) |
| UI | SvelteKit 3 / Svelte 5 SPA, fonts bundled | Polished review flow; no CDN or font calls |
| Storage | SQLite star schema (swap to Postgres later) | Zero setup on site; BI tools read it directly |
| Deploy | Docker image or `make demo`; on-premise | Data stays on the customer's machine |
| Auth | None custom (rule); demo role switch only | Hackathon rule; a real install uses the reseller's directory |
| External AI | **None** (decision F6) | No cross-border transfer question, no per-call cost |

Not built: Odoo XML-RPC adapter (go/no-go was Fri 18:00), PDF statements, OCR, email/IMAP, bank APIs.

## Legal map (secondary sources; nothing here is a legal opinion)

| Topic | Position | Status |
|---|---|---|
| Personal data | Statement lines naming individuals (sole traders) are likely personal data under Law 18-07 (as amended by Law 25-11) | UNVERIFIED — ask the legal mentor |
| ANPDP | The customer is the controller and declares the processing; we act as processor under a written contract | UNVERIFIED |
| Cross-border transfer | Design choice: on-premise, no outbound data, no external AI → no transfer by default | Interpretation, not lawyer-checked |
| Banking secrecy | Binds the bank, not the account holder processing its own statement (Law 23-09; articles not retrieved) | UNVERIFIED |
| Human oversight | Human approves every match in pilot; decisions logged with user, time, config version; reversible | Product rule, built |
| Bounced cheques | Rejection detected and linked; legal regularisation window only when the bank's notice date is known (Bank of Algeria Règlement 08-01 / Instruction 01-11 — verify current text) | Proposal only; we never file or notify |
| Prototype data | Synthetic only, labelled SYNTHETIC on every file and screen | Rule, applied |
| Prospect samples | Written consent before use; never committed to the repo (`.gitignore`: `private/`, `samples/`) | Rule |
| Selling before registration | Buyers pay a registered company issuing a facture (RC, NIF, NIS) → sell through a reseller until we are registered | Decision F3 |

Never say "Law 18-07 compliant" or "removes legal problems". Say: **"designed so your data stays on your server; here is what a lawyer must confirm."**
