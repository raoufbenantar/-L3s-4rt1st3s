#!/bin/sh
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
export MATCHPAY_ROOT="$ROOT"
export MATCHPAY_DB="${MATCHPAY_DB:-$ROOT/data/matchpay.db}"
export MATCHPAY_HOST="${MATCHPAY_HOST:-127.0.0.1}"
export MATCHPAY_PORT="${MATCHPAY_PORT:-8000}"

mkdir -p "$ROOT/data" "$(dirname -- "$MATCHPAY_DB")"
printf 'MatchPay — http://%s:%s (Ctrl-C to stop)\n' "$MATCHPAY_HOST" "$MATCHPAY_PORT"
exec "$ROOT/bin/matchpay"
