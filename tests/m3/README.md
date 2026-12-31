# Private rack experiment

M3 B only. No service integration. Do not launch the helpers directly.

## Adapter proposal and safety contract

The pinned pipewire 0.10.1 bindings have no filter module. Use a test-only
C host for the [native filter API](https://docs.pipewire.org/group__pw__filter.html)
and a narrow Rust static library compiled separately from the application.
Keep the safe DSP crate unchanged. Do not ship this adapter with Shoal.

- One main-loop owner creates ports and two separate boxed handles per rack.
  The control handle stays on the main thread. A single non-reentrant process
  callback gets exclusive access to the render handle. No borrowed Rust
  reference survives its ABI call. All Rust entry points use the C ABI and
  the harness builds with panic abort. An unexpected panic terminates the
  process. It cannot unwind into PipeWire or trigger dry fallback.
- Each C endpoint owns a fixed, aligned, initialized planar scratch block.
  Copy from dequeued mapped input into scratch before recycling. Write
  separate output scratch before copying to the checked output buffers.
  Never create Rust references to foreign audio mappings, retain addresses
  across callbacks or assume distinct PipeWire buffers do not alias.
  Bound frame counts, channel counts, offsets and mapped byte lengths.
  Missing required data invalidates the rack. Disconnected channels are
  declared explicitly. A stopped or failed render cannot reuse old output.
- The control side polls retirement and destroys retired objects. Disconnect
  and destroy filters, quiesce the data loop and only then free both handles
  exactly once on the creating thread. Forced termination relies on process
  cleanup. Keep monitoring and statistics reads separate from RT writes.
- Validate the private core and child bindings before any links. Use only
  synthetic signals. No external socket listener or desktop policy changes.

## Headless reproduction

Use the repository root on Linux with the [normal build and private fixture
dependencies](../../docs/walkthroughs.md#build-and-test), GCC with ASan/UBSan, pkg-config,
Python 3, pw-metadata, WirePlumber and dbus-daemon. Use Cargo's default target
directory and leave Python assertions on. No Wayland compositor, desktop
PipeWire connection, Shoal session, audio interface or elevated privileges
are required.

For a quick signal check run

```sh
tests/m3/build.sh
python -Bu tests/m3/signals.py 256 3 child
```

For the entire B experiment allow about ten minutes and run

```sh
tests/m3/check.sh
```

The script prints a fresh target/m3b/run-* directory. Each case writes
newline-delimited JSON there. Keep stderr for any failed assertions.
Required failures stop the run. Exploratory 128/64 results are recorded
individually. The last experiment deliberately kills or stops only children
created by the private fixture. To repeat just that gate after building use

```sh
python -Bu tests/m3/isolation.py >target/m3b/owner-isolation.jsonl
```

Run each case on its own for scoring. Each Python driver provisions a new
M0 daemon with a synthetic driver and validates the private core name and
PID. The tests change only the private settings metadata. Policy cases run
the policy-only WirePlumber profile on a disposable bus. The controller
validates the filter-reported bound ID, client PID and complete set of named
DSP ports against pw-dump before patching by port ID. No sessions are opened.

## Interpreting evidence

- In signal runs, endpoint 0 generates the input and 1 checks it. IDs 2–10
  are three mono plus six stereo racks. Local groups all nine filters in
  one process. Child gives each a separate process. Direct omits processing.
  Required steady cases need zero bad samples, missing buffers, gaps,
  clock changes, deadline misses, faults, xruns and link changes.
- Each node row reports observed samples per channel and block count, clock,
  driver, measured policy and callback p50/p95/p99/max in nanoseconds.
  Each resources entry gives CPU percent of one core and RSS KiB by PID.
  Groups map host PIDs to endpoints. The remaining PID is the server.
  Bindings map endpoints to PipeWire global ID and serial. Xruns are
  deltas by PipeWire global ID. Empty objects indicate zero increments.
- Latency path arrays are direct, one rack, two in series and a second
  single-rack branch in parallel. Compare marker positions in samples and
  monotonic source-to-receiver callback entry differences separately.
- Fault tests intentionally produce wrong samples to verify the receiver,
  followed by faulted silence and explicit fresh-worker recovery.
  Ownership checks 100 live replacements and exact control-side returns.
- Isolation compares each intervention with its own clean interval. IDs
  0 → 2 → 1 must remain intact. The independent 3 → 5 → 4 path loses
  only worker 5 and its links. A quiet unlinked worker is allowed to idle.
  Detection and reap times are measured from the intervention.

## Reliability investigation

Run these from the repository root, one command at a time. Keep assertions
enabled. Use a fresh output directory for each investigation. The full
matrix takes several minutes and about 160 MiB. The CPU cases need
`taskset`, two available logical CPUs and permission to set affinity.
They deliberately compete for two CPUs. The additional fixture uses its
own private daemon. Keep the watchdog and latency runs free of added load.

```sh
tests/m3/build.sh
out=$(mktemp -d target/m3b/investigation-XXXXXX)
python -Bu tests/m3/oracle.py
python -Bu tests/m3/reliability.py "$out/solo-child" solo child 20
python -Bu tests/m3/decode.py "$out/solo-child"
```

For the full matrix use a separate subdirectory. Preserve failures even
if another case passes. Exit status is nonzero for a failed group.

```sh
(
  status=0
  for load in solo fixture pinned cpu mixed; do
    for mode in child local direct; do
      python -Bu tests/m3/reliability.py "$out/matrix/$load-$mode" "$load" "$mode" 20 || status=1
    done
  done
  python -Bu tests/m3/decode.py "$out"/matrix/* >"$out/matrix.jsonl" || status=1
  exit "$status"
)
```

Each numbered capture contains native-endian 256-frame records per endpoint
and a JSON window with patch order and counters. Keep the entire directory,
including raw.log and FAILED markers. The decoder can run again offline.
It reports the first affected edges via input/output samples, position,
clock and producer timing. A missing upstream window at a boundary gives
no ordering evidence. The tests score the existing post-warm-up interval.

Run the unchanged full latency criteria and the shorter diagnostic
comparison separately. The latter starts a fresh graph for each path
configuration and can also decode an existing directory without a count.

```sh
python -Bu tests/m3/latency.py >"$out/latency.jsonl"
python -Bu tests/m3/serial.py "$out/serial" 20 >"$out/serial.log"
python -Bu tests/m3/serial.py "$out/serial"
python -Bu tests/m3/isolation.py --callback >"$out/callback.jsonl"
```

The callback case deliberately blocks one synthetic audio thread. Stop on
any unrelated disruption. To verify the candidate generic Filter in the
actual canvas, add the M1 headless Sway QA dependencies, then run

```sh
cargo build --locked --features gui-qa
python -Bu tests/m3/generic.py
```

This writes target/m3b/generic.png and creates temporary links only on
the private graph. The test checks that exiting Shoal removes them.

## First-edge investigation

Use the same private prerequisites as Slice B. Keep Python assertions on.
Build the three diagnostic executables and choose a fresh output directory.

```sh
tests/m3/build-age.sh
out=$(mktemp -d target/m3b/activation-XXXXXX)
tests/m3/age-run.sh "$out" ordinary 3
python -Bu tests/m3/age.py decode "$out"/* >"$out.jsonl"
```

Each round starts three fresh private graphs in order. The Rust build
instruments the existing adapter. The C build replaces the renderer with
mono multiplication and the startup fade. The DSP build uses only the
upstream buffer helper for audio with constant gain. The latter two link
without Rust. For the paired experiment run each command separately in a
fresh interval. Reserve about 80 seconds per condition and 250 MiB in total.

```sh
tests/m3/age-run.sh "$out" quiet 18
tests/m3/age-run.sh "$out" load 18
python -Bu tests/m3/age.py decode "$out"/* >"$out.jsonl"
```

The quiet label requires coordinating an actual pause in desktop activity.
The script never controls playback or services. Load adds six ordinary
busy processes for the batch. The runner collects through failures so every
condition has a denominator. **Run the decoder for the verdict.** It exits
nonzero on any wrong block, reported xrun or dependency inversion. Keep all
case folders. Each graph.json has node bindings, negotiation, link request
intervals and CPU observations. Event triples give the first zero-based
callback number, first absolute frame and total affected blocks.

The numbered files have native-endian 32-bit callback count and first raw
input deviation (one-based, zero if absent), then 32 unsigned 64-bit values
and two 256-float planes per record. See age.h for field order. The trigger
uses full steady gain, so it can fire on a legitimate startup fade. The
offline comparison accounts for this and verifies each input against the
actual producer plane at the same position. The 512-record circular history
pins after 256 subsequent callbacks on trigger. The short trial must fit
entirely from activation or decoding fails. After recording stops, normal
rendering continues through the data-loop barrier and control-side dump.
