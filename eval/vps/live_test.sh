#!/usr/bin/env bash
# =====================================================================================
# MatchPay — LIVE TEST against an external VPS loaded with messy SYNTHETIC data.
#
# What it does, end to end (everything below is logged to eval/vps/logs/):
#   1. Builds the messy dataset locally (eval/vps/build_dataset.py).
#   2. Loads it onto the VPS through FIVE independent channels:
#        scp, ssh-piped Python (no file transfer), rsync, sftp, on-VPS loopback curl.
#   3. Verifies every file landed byte-for-byte (sha256 on both sides).
#   4. Collects DOWN: rsync the remote "server" folder into the allowlisted
#      data/vps-inbox/ on this machine.
#   5. Runs the real MatchPay engine over HTTP (scan -> approve -> run), all on localhost,
#      no cloud calls, on a THROWAWAY database (MATCHPAY_DB), demo data untouched.
#   6. Verifies every bank line against the SYNTHETIC ground truth (truth.json).
#
# Reproduce:   .venv/bin/python eval/vps/build_dataset.py && bash eval/vps/live_test.sh
# Config below: VPS_HOST / VPS_PORT / VPS_USER / REMOTE_BASE.
# =====================================================================================
set -euo pipefail
cd "$(dirname "$0")/../.."                       # repo root

VPS_HOST="${VPS_HOST:-ssh.alpha.openscaler.net}"
VPS_PORT="${VPS_PORT:-9200}"
VPS_USER="${VPS_USER:-root}"
REMOTE_BASE="${REMOTE_BASE:-/srv/matchpay-live}"
SSH=(ssh -p "$VPS_PORT" -o BatchMode=yes -o ConnectTimeout=15 "$VPS_USER@$VPS_HOST")
API="http://127.0.0.1:8021"
API_LOG="eval/vps/logs/uvicorn-live-test.log"
PY=".venv/bin/python"

STAMP="$(date +%Y%m%d-%H%M%S)"
LOGDIR="eval/vps/logs"
mkdir -p "$LOGDIR" data
LOG="$LOGDIR/live-test-$STAMP.log"
[ -f "$API_LOG" ] && rm -f "$API_LOG"

step() { printf '\n========== [ %s ] STEP %s ==========\n' "$(date '+%H:%M:%S')" "$1"; }
note() { printf '  -- %s\n' "$1"; }
jqpy() { "$PY" -c "import json,sys;d=json.load(open(sys.argv[1]));$2" "$1"; }

# every line of this script AND its children is teed into $LOG (full audit of the test itself)
exec > >(tee -a "$LOG") 2>&1
echo "MatchPay live test — started $(date -Is) — log: $LOG"
echo "VPS: $VPS_USER@$VPS_HOST:$VPS_PORT   remote base: $REMOTE_BASE   (SYNTHETIC data only)"

step "1/8 build the messy dataset locally"
"$PY" eval/vps/build_dataset.py

step "2/8 preflight: SSH connectivity"
"${SSH[@]}" 'echo "connected: $(hostname) — $(uname -srm)"'

step "3/8 provision the VPS through five channels"
note "wiping $REMOTE_BASE and recreating the messy folder tree"
"${SSH[@]}" "rm -rf '$REMOTE_BASE' && mkdir -p '$REMOTE_BASE'/demo/{Banque,Compta,Drive,Telechargements,Archives/2025,_logs,_tmp} '$REMOTE_BASE'/portal"

note "channel 1/5 — scp (bank statement cp1256 + invoice export)"
scp -P "$VPS_PORT" -q "eval/vps/build/scp/Banque/releve_decembre_compte001.csv" "eval/vps/build/scp/Compta/factures_ouvertes.csv" \
    "$VPS_USER@$VPS_HOST:$REMOTE_BASE/demo/Compta/" && \
"${SSH[@]}" "mv '$REMOTE_BASE/demo/Compta/releve_decembre_compte001.csv' '$REMOTE_BASE/demo/Banque/'"

note "channel 2/5 — python piped over ssh (decoy statement + junk, no transfer protocol)"
"${SSH[@]}" "python3 - --base '$REMOTE_BASE'" < eval/vps/build/remote_gen.py

note "channel 3/5 — rsync (xlsx 'Google Sheets' customers + junk, merged into demo/Drive)"
rsync -a -e "ssh -p $VPS_PORT" "eval/vps/build/rsync/Drive/" "$VPS_USER@$VPS_HOST:$REMOTE_BASE/demo/Drive/"

note "channel 4/5 — sftp (duplicate statement + customer master)"
printf 'cd %s/demo/Banque\nput "eval/vps/build/sftp/Banque/releve_decembre_compte001 - copie.csv"\ncd %s/demo/Compta\nput "eval/vps/build/sftp/Compta/clients_master.csv"\n' \
       "$REMOTE_BASE" "$REMOTE_BASE" | sftp -P "$VPS_PORT" -q -b - "$VPS_USER@$VPS_HOST"

note "channel 5/5 — curl over loopback ON the VPS (portal export, real HTTP download)"
scp -P "$VPS_PORT" -q eval/vps/build/portal/portal.csv "$VPS_USER@$VPS_HOST:$REMOTE_BASE/portal/"
"${SSH[@]}" "python3 -m http.server 8099 --directory '$REMOTE_BASE/portal' >/dev/null 2>&1 & SRV=\$!;
        sleep 1; curl -fsS http://127.0.0.1:8099/portal.csv -o '$REMOTE_BASE/demo/Telechargements/paiements_portal.csv';
        kill \$SRV; echo 'curl: downloaded paiements_portal.csv over HTTP'"

note "ground truth goes NEXT TO the server folder, outside demo/ (never scanned)"
scp -P "$VPS_PORT" -q eval/vps/build/truth.json "$VPS_USER@$VPS_HOST:$REMOTE_BASE/truth.json"

step "4/8 verify what landed (remote inventory + sha256)"
"${SSH[@]}" "cd '$REMOTE_BASE/demo' && find . -type f -exec sha256sum {} + | sort -k2"
"${SSH[@]}" "cd '$REMOTE_BASE' && sha256sum truth.json" && "${SSH[@]}" "cat '$REMOTE_BASE/truth.json'" > eval/vps/build/truth_remote.json
diff -q eval/vps/build/truth.json eval/vps/build/truth_remote.json && note "truth.json intact on the VPS"

step "5/8 collect DOWN: mirror the remote folder into the allowlisted local root"
rm -rf data/vps-inbox
rsync -a --stats -e "ssh -p $VPS_PORT" "$VPS_USER@$VPS_HOST:$REMOTE_BASE/demo/" data/vps-inbox/
note "local sha256 of every collected file:"
(cd data/vps-inbox && find . -type f -exec sha256sum {} + | sort -k2)

step "6/8 start MatchPay locally (throwaway DB, port 8021, no external calls)"
# MATCHPAY_SCAN_ROOTS scopes this scripted session to the VPS mirror only (a documented
# override of config/sources.yaml); the web-UI demo keeps scanning data/inbox as well.
MATCHPAY_DB="$PWD/$LOGDIR/vps_live-$STAMP.db" MATCHPAY_SCAN_ROOTS="$PWD/data/vps-inbox" \
    .venv/bin/uvicorn matchpay.api:app --host 127.0.0.1 --port 8021 >> "$API_LOG" 2>&1 &
APP_PID=$!
trap 'kill $APP_PID 2>/dev/null || true' EXIT
for i in $(seq 1 30); do curl -fsS "$API/api/health" >/dev/null 2>&1 && break; sleep 0.5; done
note "health: $(curl -fsS "$API/api/health")"
note "collection state: $(curl -fsS "$API/api/sources/state")"

step "7/8 the real collection flow: scan -> admin approval -> ingest -> match"
curl -fsS "$API/api/sources/scan?user=admin" -o "$LOGDIR/scan-$STAMP.json"
note "scan saved to $LOGDIR/scan-$STAMP.json"
"$PY" - "$LOGDIR/scan-$STAMP.json" <<'EOF'
import json, sys
d = json.load(open(sys.argv[1]))
print(f"  scanned {d['scanned']} files in {d['seconds']}s — proposal:")
for k, v in d["proposal"].items():
    c = next(c for c in d["candidates"] if c["id"] == v)
    print(f"    {k:14s} -> {c['name']}  (conf {c['confidence']})")
print("  classification of every candidate:")
for c in sorted(d["candidates"], key=lambda c: (-c["confidence"], c["name"])):
    print(f"    [{c['kind']:14s}] conf={c['confidence']:<4} ingest={str(c['ingestible']):<5} {c['folder']}/{c['name']}  ({c['reason']})")
EOF

IDS=$("$PY" - "$LOGDIR/scan-$STAMP.json" <<'EOF'
import json, sys
d = json.load(open(sys.argv[1]))
want = {"bank_statement": "releve_decembre_compte001.csv",      # the admin CHOOSES the December statement
        "invoices": "factures_ouvertes.csv",
        "customers": "Suivi encaissements (2).xlsx"}           # and the Excel file as customers
by_name = {c["name"]: c["id"] for c in d["candidates"]}
print(" ".join(by_name[n] for n in want.values()))
EOF
)
read -r STMT INV CUST <<<"$IDS"
note "approving: statement=$STMT invoices=$INV customers=$CUST (ids from the scan)"
curl -fsS -X POST "$API/api/sources/approve" -H 'content-type: application/json' \
     -d "{\"statement\":\"$STMT\",\"invoices\":\"$INV\",\"customers\":\"$CUST\",\"user\":\"admin\"}" \
     -o "$LOGDIR/approve-$STAMP.json"
"$PY" - "$LOGDIR/approve-$STAMP.json" <<'EOF'
import json, sys
s = json.load(open(sys.argv[1]))
print(f"  ingested: {s['counts']['lines']} bank lines, {s['counts']['invoices']} invoices, {s['counts']['customers']} customers")
EOF

curl -fsS -X POST "$API/api/run" -H 'content-type: application/json' -d '{"user":"admin"}' -o "$LOGDIR/run-$STAMP.json"
curl -fsS "$API/api/status" -o "$LOGDIR/status-$STAMP.json"
curl -fsS "$API/api/lines" -o "$LOGDIR/lines-$STAMP.json"
curl -fsS "$API/api/audit" -o "$LOGDIR/audit-$STAMP.json"
note "run summary: $(cat "$LOGDIR/run-$STAMP.json" | head -c 400)"

step "8/8 verify every bank line against the SYNTHETIC ground truth"
set +e
"$PY" - eval/vps/build/truth_remote.json "$LOGDIR/lines-$STAMP.json" <<'EOF'
import json, sys
truth = {t["row"]: t for t in json.load(open(sys.argv[1]))["lines"]}
lines = {l["row"]: l for l in json.load(open(sys.argv[2]))}
ok = bad = 0
print(f"{'row':>3} {'amount':>10}  {'customer':<9} {'invoices':<28} {'band':<11} {'method':<9} conf  verdict")
for row in sorted(truth):
    t, l = truth[row], lines.get(row)
    if l is None:
        print(f"{row:>3}  MISSING LINE"); bad += 1; continue
    got_cust = l["customer_key"]
    got_inv = sorted([a["invoice_no"] for a in l["allocations"]])
    exp_inv = sorted([i[0] for i in (t["invoices"] or [])])
    amt_ok = abs(l["amount"] - t["amount"]) < 0.005
    cust_ok = got_cust == t["customer"]
    inv_ok = got_inv == exp_inv
    verdict = "OK" if (amt_ok and cust_ok and inv_ok) else "MISMATCH"
    ok, bad = (ok + 1, bad) if verdict == "OK" else (ok, bad + 1)
    inv_txt = ",".join(got_inv) or "-"
    print(f"{row:>3} {l['amount']:>10.2f}  {str(got_cust or '-'):<9} {inv_txt:<28} {str(l['band']):<11} {str(l['method']):<9} "
          f"{l['confidence'] if l['confidence'] is not None else '-':<5} {verdict}"
          + ("" if verdict == "OK" else f"   expected customer={t['customer']} invoices={exp_inv}"))
print(f"\nRESULT: {ok}/{ok + bad} bank lines match the ground truth")
raise SystemExit(0 if bad == 0 else 1)
EOF
VERDICT=$?
set -e

echo
step "done — $VERDICT (0 = all verified)"
echo "Evidence pack for this run (all under $LOGDIR/):"
echo "  live-test-$STAMP.log   full script log (this file)"
echo "  scan-$STAMP.json       discovery proposal (what the engine saw in the VPS data)"
echo "  approve-$STAMP.json    ingestion result"
echo "  run-$STAMP.json        matching summary"
echo "  lines-$STAMP.json      every bank line with its match and reasons"
echo "  audit-$STAMP.json      MatchPay's own append-only audit trail of this session"
echo "  uvicorn-live-test.log  server log"
exit "$VERDICT"
