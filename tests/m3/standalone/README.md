# Private PipeWire activation case

Linux, Python 3 with assertions enabled, GCC, pkg-config, PipeWire headers,
pipewire, pw-link, pw-dump, pw-metadata and pw-mididump. Tested on 1.6.12.
Work in the extracted package root. No Cargo, Rust, Shoal executable, desktop
socket or session manager is used. Keep the output directories for analysis.

## Full fixture, C only

This preserves the private daemon, registration sequence, synthetic driver
and four-path topology in which previous-quantum delivery was observed.
The executable named dsp uses pw_filter_get_dsp_buffer on every endpoint.
The executable named c uses explicit dequeue and queue with a startup fade.
Use a fresh output directory each time.

```sh
tests/m3/build-age.sh --c-only
out=$(mktemp -d target/m3b/repro-XXXXXX)
for i in $(seq 1 12); do
    for mode in c dsp; do
        python3 -Bu tests/m3/age.py "$out/$i-$mode" "$mode" || break 2
    done
done
python3 -Bu tests/m3/age.py decode "$out"/* >"$out.jsonl"
```

The decoder returns 1 on errors. A previous event indicates complete
sample-for-sample agreement with the preceding output and disagreement
with the current one. The three event fields are first callback index,
absolute frame and count. Keep the full case directory. Failures are
intermittent. To replay the supplied captures offline, expect five failing
cases and one clean comparison.

```sh
saved=$(mktemp -d)
tar -xJf docs/reports/M3-slice-B-activation/captures.tar.xz -C "$saved"
python3 -Bu tests/m3/age.py decode "$saved"/*
```

## Smaller stock-daemon comparison

Only edge.c and reproduce.py are needed. These launch a fresh daemon in a
temporary runtime and verify its name and PID before linking. The shortest
case is source → gain → sink. Use --warm to start a direct branch first,
--fan for four parallel gain paths with the direct branch, --sinks-first
to register receivers before the final gain nodes, --serial to put another
gain before each final gain, or --overlap to overlap link requests. Serial
and overlap are mutually exclusive. Use 1–64 starts per command.

```sh
python3 -Bu tests/m3/standalone/reproduce.py /tmp/edge-$$ 8 --fan --sinks-first --serial
```

Each tuple gives incorrect samples and exact previous-block sample
matches for one process in names order. The files give clock position,
first input and output values, mismatch count, previous matches,
monotonic time after helper calls, input present and output present.
Any mismatch fails the run. This reduction has yet to exhibit the delay.
