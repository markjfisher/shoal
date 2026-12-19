# Private activation experiment

Run from the repository root with the [M3 test dependencies](../README.md).
Use normal Python with assertions enabled. The live probe starts disposable M0
servers and test clients. It kills only the target child in each graph.
These are diagnostic commands. A refused stage, short capture or signal error
returns 1 after the batch. Inspect every record. Do not retry until green.

```sh
tests/m3/lifecycle/build.sh
root=$(mktemp -d target/m3b/lifecycle-XXXXXX)
python -Bu tests/m3/lifecycle/run.py "$root/main" 12
python -Bu tests/m3/lifecycle/run.py "$root/fresh" 4 fresh
```

The first two main rounds include both passive variants. Each later round
compares ordinary and inactive construction. The optional fresh batch replaces
the passive helpers on recovery. The current controller waits for deliveries
during recovery as described in the [report](../../../docs/reports/M3-slice-B-lifecycle.md).
Use a new directory per batch. Retain the printed JSON lines and directory.

## Offline replay of the submitted evidence

No build or server required on a little-endian host. Expected exit statuses
are 1, 1 and 0. Each sorted comparison should be empty.

```sh
saved=docs/reports/M3-slice-B-lifecycle
tmp=$(mktemp -d)
tar -xJf "$saved/signals.tar.xz" -C "$tmp"
for group in life-1 life-fresh life-window; do
    rc=0
    python -Bu tests/m3/lifecycle/run.py "$tmp/$group" > "$tmp/$group.jsonl" || rc=$?
    echo "$group exit $rc"
    diff -u <(sort "$saved/$group.jsonl") <(sort "$tmp/$group.jsonl")
done
```

Each result.json contains registry snapshots and generation IDs. Numeric
files identify clients in run.py, with first for the original target.
Each 3,136-byte frame stores eight native uint64 values (position, clock ns,
driver, frames, rate denominator, input and output masks, fault), then three
256-float planes (input and two outputs). Check masks before interpreting
planes. A full 512-entry array aborts the capture. The callback copies owned
scratch data. The command loop writes after a data-loop barrier.
