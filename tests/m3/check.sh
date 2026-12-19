#!/bin/bash
# Keep isolation last. Never advance past a failed gate.
set -euo pipefail
cd "$(dirname "$0")/../.."
tests/m3/build.sh
results=$(mktemp -d target/m3b/run-XXXXXX)
echo "Evidence in $results"
run_case() {
  local name=$1
  shift
  echo "Running $name"
  python -Bu "$@" > "$results/$name.jsonl"
}
run_case boundaries tests/m3/boundaries.py
run_case faults tests/m3/faults.py
run_case ownership tests/m3/ownership.py
run_case latency tests/m3/latency.py
for n in 1024 256; do
  for mode in direct local child; do
    run_case "$mode-$n" tests/m3/signals.py "$n" 60 "$mode"
  done
done
for n in 128 64; do
  if ! run_case "child-$n" tests/m3/signals.py "$n" 10 child; then
    echo "Exploratory /$n did not pass. Inspect the result." >&2
  fi
done
run_case isolation tests/m3/isolation.py
echo "All required B cases passed. Stop for review."
