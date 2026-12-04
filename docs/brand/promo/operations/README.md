# MatchPay: the operations in 60 seconds

Output: `../matchpay-operations-60s.mp4` (1920×1080, 60 fps, H.264 + AAC). On-screen text is in French, with identity v2 colours: midnight and violet, with amber only for "matched" moments.

## Storyboard

| Time | Chapter | What happens |
|---|---|---|
| 0–7 s | Intro | Scattered statements, invoices, logs and Arabic/Latin names. "Qui a payé quoi ?" They collapse into the drawn mark (amber check), followed by the wordmark and tagline. |
| 7–19 s | 01 Moteur de collecte | The discovery gate: a radar sweep over allowlisted folders and ports, header-only reads (≤ 2 KB), confidence routing (≥ 0.85 / 0.50–0.85 / < 0.50), a signed HMAC manifest, then per-source admin approval that lazily starts the connectors. Kill switch. |
| 19–27 s | 01 (continued) | Connector mesh, PII scrubbing (password, phone and NIN masked), idempotent SHA-256 staging with a duplicate rejected, and Drain log templates. |
| 27–35 s | 02 Plateforme BI | The star schema assembles with SCF accounts and REA roles. One identity across Odoo, the bank and Excel (Arabic ↔ Latin consonant skeleton). PROV-O lineage. |
| 35–45 s | 03 Bank Match | One bank line through classify → rules → calibrated model → subset-sum → ledger invariants. "Rapproché" (amber), the human presses A, and `odoo_payments.csv` is exported. |
| 45–54 s | 04 Agent de processus | An OCEL timeline (one event, three invoices, counted once). Clusters scored by System 1. Format A (−9 clicks, dry run, 14-day shadow, admin activation) and Format B (22 → 4 clicks, human kept). |
| 54–60 s | 05 Garanties | Systems 0/1/2, the facts (100 % on-site, no LLM in Bank Match, 72.9 % confident coverage on synthetic set B, test counts), then the final lockup. |

Example numbers come from the synthetic demo data and the repo's own results. The 12,480 log lines, the escalated `caisse.sqlite` item and the cluster frequencies are illustrative and labelled as a demo on screen.

## Rebuild

```bash
npm i puppeteer-core@24            # anywhere; point PUPPETEER_FROM at that package.json
node audio.mjs                     # -> soundtrack.wav
PUPPETEER_FROM=/path/to/package.json node render.mjs --fps 60 --out ../matchpay-operations-60s.mp4 --audio soundtrack.wav
PUPPETEER_FROM=/path/to/package.json node render.mjs --stills 3.4,11,22.4,38.9   # review frames -> stills/
```

You can also open `index.html` in Chrome for a live preview: space pauses, ←/→ seeks by 2 s, and `?t=35` starts at 35 s. Every frame is a pure function of time (`renderFrame(t)` in `scenes.js`), so you can change one scene's timing without touching the others. Fonts (OFL) are bundled in `fonts/`.
