# Concept video: MatchPay connects to a company machine (real simulation)

Output: `../matchpay-vm-connection-simulation.mp4` (1920×1080, 79 s). Left: the simulated company machine's activity. Right: the **real** MatchPay app (Rust backend + web) working on it. Nothing in the right pane is mocked.

The "virtual machine" is a simulation on 127.0.0.1, not a hypervisor guest. `vm_sim.py` (Python stdlib only) builds a small wholesaler's server and keeps it busy:

- `srv/Banque`, `srv/Compta`, `srv/ERP`: statement, customer and invoice exports (copied from the synthetic `data/demo`);
- `srv/Caisse/journal.sqlite`: a back-office journal with 40 historic runs of two workflows, plus new rows every few seconds;
- `srv/Logs/odoo-server.log`: an ERP log that grows live, including a bearer token MatchPay must mask;
- port 8069: a mock Odoo that logs every TCP connection, so you can see MatchPay's connect-only probe;
- port 8090: the terminal view (`/term`) and the split-screen stage (`/stage`).

`run.sh` starts the simulation and a MatchPay Rust server whose allowlist contains only the simulated `/srv`. Settings are the product's, except a 2-second connector poll.

## What the video shows

1. The gate scans: ports probed (connect only), headers read (≤ 2 KB), each source classified and routed. Nothing is ingested.
2. The admin approves the journal, the ERP log and the customer list, and only those connectors start.
3. Records arrive as the machine writes them. Secrets are masked and identities are linked across sources.
4. The process agent mines the journal into OCEL events and recurring workflows. It returns Format A (dry run passed → 14-day shadow, admin-activated) and Format B (human kept, clicks cut).
5. The kill switch stops collection and every connector.

## Re-run

```bash
cargo build -p matchpay-server            # from backend/
WORK=/tmp/matchpay-vm-sim ./run.sh         # then open http://127.0.0.1:8090/stage
PUPPETEER_FROM=/path/to/package.json node record.mjs --out /tmp/vm.webm
ffmpeg -i /tmp/vm.webm -c:v libx264 -crf 18 -pix_fmt yuv420p -r 30 ../matchpay-vm-connection-simulation.mp4
kill $(cat /tmp/matchpay-vm-sim/*.pid)
```
