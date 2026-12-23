#!/usr/bin/env bash
# usage: perf.sh [--baseline DIR]; walks through the application in release mode (app/src/perf_scenarios.rs) and prints the slowest steps.
# Output: tmp/perf/TIME/ (steps.tsv, run.log, summary.txt), tmp/perf/last points at it. PERF_ROUNDS=N repeats the walk N times (default 3).
# --baseline tmp/perf/OTHER adds the ratio to an earlier run; compare only runs made under a similar load. CARGO_RUNNER replaces cargo.
set -euo pipefail
cd "$(dirname "$0")/.."
dir="tmp/perf/$(date +%Y%m%d_%H%M%S)"
mkdir -p "$dir"
binary="$("${CARGO_RUNNER:-cargo}" test --release -p mykrut --bin mykrut --no-run 2>&1 | tee "$dir/build.log" | sed -n 's/.*Executable.*(\(.*\))$/\1/p')"
[ -n "$binary" ] || { tail -20 "$dir/build.log" >&2; exit 1; }
binary="$(realpath "$binary")"
echo "load before: $(cut -d' ' -f1-3 /proc/loadavg)" | tee "$dir/load.txt" >&2
code=0
(cd app && PERF_OUT="$OLDPWD/$dir" "$binary" perf_scenarios --ignored --nocapture) > "$dir/run.log" 2>&1 || code=$?
echo "load after: $(cut -d' ' -f1-3 /proc/loadavg)" | tee -a "$dir/load.txt" >&2
ln -sfn "$(basename "$dir")" tmp/perf/last
if [ "$code" != 0 ]; then tail -20 "$dir/run.log" >&2; fi
[ -f "$dir/steps.tsv" ] || exit 1
python3 -I ../zelazo/tools/perf/summary.py "$dir" "$@" | tee "$dir/summary.txt"
exit "$code"
