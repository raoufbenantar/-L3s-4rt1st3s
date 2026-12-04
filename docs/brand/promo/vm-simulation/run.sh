#!/usr/bin/env bash
# Start the simulated company machine and a MatchPay Rust server pointed at it.
#   WORK=/tmp/matchpay-vm-sim ./run.sh        (then: node record.mjs, or open http://127.0.0.1:8090/stage)
# Everything listens on 127.0.0.1 only. Data is synthetic (copied from data/demo).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/../../../.." && pwd)"
WORK="${WORK:-/tmp/matchpay-vm-sim}"
BIN="${MATCHPAY_BIN:-$REPO/backend/target/debug/matchpay}"
rm -rf "$WORK" && mkdir -p "$WORK/mproot/config" "$WORK/generated"
for d in models web data eval; do ln -s "$REPO/$d" "$WORK/mproot/$d"; done
cp -r "$REPO/config/processes" "$REPO/config/company_demo.yaml" "$WORK/mproot/config/"
# Same settings as the product, with a 2-second poll so the video shows records arriving.
sed -e 's/poll_interval_ms: 30000/poll_interval_ms: 2000/' \
    -e "s#generated_profiles: data/generated/profiles#generated_profiles: $WORK/generated/profiles#" \
    -e "s#generated_processes: data/generated/processes#generated_processes: $WORK/generated/processes#" \
    -e "s#manifest_key: data/generated/manifest.key#manifest_key: $WORK/generated/manifest.key#" \
    "$REPO/config/platform.yaml" > "$WORK/mproot/config/platform.yaml"
cat > "$WORK/mproot/config/sources.yaml" <<YAML
# Allowlist for the simulation: only the virtual machine's shared folder.
enabled: true
roots:
  - $WORK/vm/srv
max_depth: 4
max_files: 500
max_bytes: 50000000
YAML
python3 "$HERE/vm_sim.py" --root "$WORK/vm" --repo "$REPO" --matchpay http://127.0.0.1:8016 > "$WORK/vm.log" 2>&1 &
echo $! > "$WORK/vm.pid"
MATCHPAY_ROOT="$WORK/mproot" MATCHPAY_DB="$WORK/matchpay.db" MATCHPAY_PORT=8016 MATCHPAY_SCAN_ROOTS= "$BIN" > "$WORK/matchpay.log" 2>&1 &
echo $! > "$WORK/matchpay.pid"
sleep 2
echo "stage: http://127.0.0.1:8090/stage   matchpay: http://127.0.0.1:8016   stop: kill \$(cat $WORK/*.pid)"
