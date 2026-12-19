#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
dir=$1
condition=$2
count=$3
mkdir -p "$dir"
[[ $count -gt 0 && $count -le 24 ]]
case $condition in
    quiet|ordinary) ;;
    load)
        pids=()
        trap 'kill "${pids[@]}" 2>/dev/null || true' EXIT
        for i in {1..6}; do
            python -c 'import time
end=time.monotonic()+180
while time.monotonic()<end: pass' &
            pids+=($!)
        done ;;
    *) exit 1 ;;
esac
for ((i=1;i<=count;i++)); do
    for mode in rust c dsp; do
        echo "$(date -u +%T) $condition-$i-$mode"
        python -Bu tests/m3/age.py "$dir/$condition-$i-$mode" "$mode"
    done
done
if [[ $condition == load ]]; then kill -0 "${pids[@]}"; fi
