#!/bin/bash
# One original 60 s B comparison, changing only the initial quantum.
set -euo pipefail -C
cd "$(dirname "$0")/../../.."
mkdir -p target/d5/steady
n=$1
mode=$2
[[ $n =~ ^(256|1024)$ && $mode =~ ^(direct|local|child)$ ]] || exit 2
PYTHONPATH=tests/m3 python -Bu -c "from signals import streams; streams($n,60,'$mode',matched=True)" >"target/d5/steady/$mode-$n.jsonl"
