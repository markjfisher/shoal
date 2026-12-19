# Private PipeWire 1.6.12 activation probes

Run from the checkout or extracted diagnostic bundle root on Linux x86-64.
The captured pair and deterministic reduction are sufficient for review.
No desktop daemon or Rust build is needed. Leave Python assertions enabled.

## Verify the saved pair offline

```sh
d=docs/reports/M3-slice-B-internals
saved=$(mktemp -d)
tar -xJf "$d/matched.tar.xz" -C "$saved"
python3 -Bu tests/m3/internal/compare.py "$saved" >"$saved/checked.jsonl"
diff -u "$d/comparison.jsonl" "$saved/checked.jsonl"
python3 -Bu tests/m3/age.py decode "$saved/8" "$saved/34"
```

The comparison exits 0 when both **recorded outcomes** match the evidence.
The signal decoder exits 1 because case 8 violates zero delay. Each case
contains all nine native-endian plane captures, negotiation, relative loaded
library paths and internal event streams. The fixture numbers are local to
each graph. Use graph.json to translate to PipeWire node IDs.

## Rebuild and replay

Use GCC, pkg-config, PipeWire 1.6.12 development headers, curl, tar, xz,
Python 3, Meson and Ninja. The original run used Meson 1.12.1 and Ninja
1.13.2 in a private virtual environment. If needed, provision them locally.

```sh
uv venv target/pw-lab/env
uv pip install --python target/pw-lab/env/bin/python meson==1.12.1 ninja==1.13.2
source target/pw-lab/env/bin/activate
```

Use a fresh extraction for a clean build. The script downloads the pinned
upstream tarball unless already present and checks its SHA-256. No install
step exists. The replay extracts pristine copies of filter.c and impl-port.c
from the verified archive. It compiles them with the private build headers
and removes unused sections. The replay executable needs no daemon, sleeps,
service connection or external libpipewire. Only logging is stubbed.

```sh
tests/m3/internal/build.sh
tests/m3/internal/replay.sh
```

The last command is expected to exit 1. To run the three orders separately
after compilation use the following commands. In each case a late sample
is a failure. The split control changes only output list registration timing
relative to early.

```sh
target/pw-lab/build/replay early
target/pw-lab/build/replay mid
target/pw-lab/build/replay split
```

## Optional live reproduction on the private graph

The instrumented run additionally needs the M0 command-line dependencies
including pw-dump, pw-link, pw-metadata and pw-mididump. The build script
only edits the private extraction on first setup. Library and plugin search
paths are supplied in the child environment. Never export them into the
desktop session. The runner verifies the M0 private core name and PID and
checks loaded PipeWire and SPA mappings on the server and nine clients.

```sh
out=$(mktemp -d target/pw-lab/trials-XXXXXX)
python3 -Bu tests/m3/internal/run.py "$out/starts" 36 >"$out/starts.jsonl"
```

The runner permits 1–48 fresh starts per invocation. It preserves each
window before checking it and returns nonzero on signal errors, xruns or
dependency inversions. The activation interleaving is timing-sensitive.
The case numbers in compare.py apply only to the supplied capture pair.

## Trace key

Each journal is bounded to 8,192 records per instrumented translation unit
per process. The constructor creates and clears its private mapping. Event
writes reserve a slot atomically and take a monotonic timestamp. They can
affect timing. The collector copies the journal after the sample window
while normal processing continues. Use the recorded window for correlation,
since the final events can include later cycles or an incomplete write.

Each text line contains monotonic ns, tag and six integers. Unused trailing
fields are zero. Directions 0/1 are input/output. Status 1/2 means NEED_DATA
or HAVE_DATA. 4294967295 denotes an invalid ID or absent I/O.

| Tag | Fields after tag |
| --- | --- |
| 1, 2 | Filter scan before and after callback. Frame, direction, status, ID, queued and available counts |
| 3 | Filter publication. Frame, ID, remaining queued and available counts |
| 4, 5 | Successful dequeue and queue request before push. Direction, ID, queued and available counts |
| 6 | Buffer I/O change. Direction, port ID, bound flag, buffer count |
| 10, 11 | Peer mix attached or port added to RT list. Node, direction, mix port if applicable |
| 12, 13 | Normal tee copy or reliable tee check. Frame, local status and ID, peer status and ID, mix port |
| 20 | Target activated. Source, target, required, pending, exported, async |
| 21 | Driver before reset. Driver, target, required, pending, status, active driver |
| 22 | Node awake. Frame, node, prepared, required, pending |
| 23 | Trigger attempt. Source, target, required, pending, status |
| 30 | Mixer output inspection. Frame, status, ID, cycle parity |
| 31 | Mixer input inspection. Frame, status, ID, input port, buffer count |
| 32 | Mixer result. Frame, output ID, number of contributing inputs |
