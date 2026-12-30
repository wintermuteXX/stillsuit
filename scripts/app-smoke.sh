#!/usr/bin/env bash
# Start test of the real app: runs a debug build (with the UI built in) against an empty config, lets its self-test
# (ui/src/selftest.ts, STILLSUIT_BENCH_TEST: catalogue, benchmark scenarios, links, API examples, header, refusals) run and
# checks that every step reported. Needs a display; CI runs it under xvfb-run.
#   scripts/app-smoke.sh [path/to/stillsuit-app]
set -euo pipefail
bin="${1:-target/debug/stillsuit-app}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
export STILLSUIT_SELFTEST=1 STILLSUIT_BENCH_TEST=1 STILLSUIT_CONFIG_DIR="$tmp/config" STILLSUIT_DATA_DIR="$tmp/data"
export STILLSUIT_OUT="${STILLSUIT_OUT:-$tmp/out}" # the picture of the demo room
log="$tmp/app.log"
# The self-test quits the app at its end; the timeout is only for a hang.
timeout 180 "$bin" >"$log" 2>&1 || true
grep '\[selftest\]' "$log" || true

fail=0
expect() { # step name, and whether it must succeed (ok) or must be refused (refused)
  local line
  line="$(grep -F "\"step\":\"$1\"" "$log" | head -1 || true)"
  if [ -z "$line" ]; then echo "MISSING: $1"; fail=1
  elif [ "$2" = ok ] && ! grep -q '"ok":true' <<<"$line"; then echo "FAILED: $1"; fail=1
  elif [ "$2" = refused ] && ! grep -q '"ok":false' <<<"$line"; then echo "NOT REFUSED: $1"; fail=1
  fi
}
expect bots_list ok
# Benchmarks and duels are scenarios since #55 step 4: listed with the scenarios, scored on the results board.
expect "bench scenarios listed" ok
for s in speedrun:benchmark duel-near:duel; do
  grep -F '"step":"bench scenarios listed"' "$log" | grep -qF "\"$s:" || { echo "MISSING in the scenario list: $s"; fail=1; }
done
expect "results_board duel-near" ok
expect bench_server_status ok
expect api_examples ok
expect links_list ok
expect "room view without eval" ok
expect "room view draws a room" ok
expect "bot_detect folder" refused
expect "open_url refuses non-https" refused
grep -q '"step":"header"' "$log" || { echo "MISSING: header"; fail=1; }
grep -q '"step":"header".*Settings' "$log" || { echo "header without the Settings tab"; fail=1; }

if [ "$fail" -ne 0 ]; then
  echo "--- last lines of the app's output ---"
  tail -40 "$log"
  exit 1
fi
echo "app start test passed"
