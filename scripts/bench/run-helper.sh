#!/bin/sh
# Thin wrapper: run the real helper latency benchmark with safe defaults.
# Usage: scripts/bench/run-helper.sh [extra goldendive bench flags]
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
BIN=${GOLDENDIVE_BIN:-}
if [ -z "$BIN" ]; then
  if [ -x "$ROOT/target/release/goldendive" ]; then
    BIN="$ROOT/target/release/goldendive"
  elif [ -x "$ROOT/target/debug/goldendive" ]; then
    BIN="$ROOT/target/debug/goldendive"
  else
    echo "goldendive binary not found; build with: cargo build -p gd-cli --bin goldendive" >&2
    exit 3
  fi
fi

REPS=${GOLDENDIVE_BENCH_REPS:-20}
WARMUP=${GOLDENDIVE_BENCH_WARMUP:-3}
TIMEOUT_MS=${GOLDENDIVE_BENCH_TIMEOUT_MS:-5000}

exec "$BIN" bench \
  --helper-only \
  --reps "$REPS" \
  --warmup "$WARMUP" \
  --timeout-ms "$TIMEOUT_MS" \
  "$@"
