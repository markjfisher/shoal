# M3 Slice B · PipeWire output activation order

19 December 2026 · [Previous investigation](M3-slice-B-activation.md) · [Diagnostic bundle](M3-slice-B-internals/diagnostics.tar.xz) · [Reproduction guide](../../tests/m3/internal/README.md) · [Submitted PipeWire issue #5667](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5667) · [Original draft](M3-slice-B-internals/upstream.md)

**The mechanism is established for the newly captured failure. Keep the zero-delay gate open.** A running native filter published its first output before its output port was registered for forwarding on the real-time loop. That left the first buffer marked ready. On the next cycle the current block queued behind it. From then on the receiver consistently consumed the preceding block, despite correct callback ordering. The approved process architecture is unchanged. No correction has been applied.

## Live evidence

The private build used upstream PipeWire 1.6.12, the M0 synthetic driver at 48 kHz / 256 frames, independent native clients and the upstream DSP buffer helper on all endpoints. A direct branch, two single-rack branches and a two-rack branch shared the driver. The first-edge decoder retained its exact comparisons from activation. No compensating delay, startup discard or production graph was involved.

[36 measured starts](M3-slice-B-internals/starts.jsonl) yielded 108 final rack edges. All 106 edges starting together were aligned. Of two producers that supplied an output one quantum early, one stayed aligned and one failed. There were zero reported xruns and zero clock-tick or producer-order inversions across 31,675 comparable dependencies. These are observations under instrumentation, with no controlled quiet/load comparison in this phase. They do not estimate deployment risk.

[Matched raw captures](M3-slice-B-internals/matched.tar.xz) · [Machine-checked chronology](M3-slice-B-internals/comparison.jsonl)

Both cases use a single gain stage feeding a receiver, on different branches and separate starts. Numbers in the table are local endpoint labels. Times are microseconds relative to first filter publication. They are probe timestamps, with finite overhead. The important observations are the order and I/O state.

| Observation | Aligned, case 34, 2 → 6 | Delayed, case 8, 5 → 8 |
| --- | ---: | ---: |
| First producer frame | 25,808,236,005 | 25,806,467,763 |
| First receiver frame | 25,808,236,261 | 25,806,468,019 |
| Output I/O binding observed | −56.886 | −3.657 |
| Output port joins RT forwarding list | −56.605 | +2.364 |
| Filter's initial output scan | −7.213 | −5.982 |
| Buffer 0 published to local I/O | 0 | 0 |
| Peer attached to forwarding list | +16.421 | +55.523 |
| First receiver mixer input ID | 1 | 0 |
| Exact current receiver blocks | 110/110 | 0/108 |
| Exact previous receiver blocks | 0/110 | 108/108 |

**Two registrations matter.** Adding the producer output port to the node's RT list enables the local forwarding function (the PipeWire tee). Attaching a peer determines which links receive a copy. Both peers attached after first publication. Only the failing producer still lacked the local forwarding function at the end of its first process cycle.

### Healthy sequence

1. Output I/O was bound and the output port was on the RT list before the producer scanned its ports. The DSP helper acquired buffer 0 and queued it. The filter popped it, set local I/O to HAVE_DATA and had no queued buffer left.
2. The normal tee ran with no peer attached yet. Its loop had no destination. Its final action set local I/O to NEED_DATA. There was no transfer to a receiver on this cycle.
3. At the next scan the local state was NEED_DATA with ID 0. Buffer 0 could be recycled. The helper supplied current buffer 1, the filter published it and the tee copied ID 1 to the peer. The receiver mixer consumed ID 1. The queue stayed empty after publication.

### Failing sequence

1. The first scan saw no output I/O. Binding happened during processing, before the helper acquired buffer 0. The filter published ID 0 as HAVE_DATA. The output port joined the RT list only after the processing pass. No tee ran to return local I/O to NEED_DATA.
2. At the next scan the status was still HAVE_DATA with ID 0. The helper acquired and queued current buffer 1. With ID 0 outstanding, the filter skipped the publication pop. The now-registered tee copied ID 0 to the peer and set local I/O to NEED_DATA. The receiver mixer took ID 0. Current buffer 1 remained queued.
3. Next cycle the helper queued newly rendered ID 0 behind ID 1. The filter popped ID 1, leaving one queued. This one-buffer backlog persisted. The observed mixer input IDs alternated 0, 1, 0, 1 instead of 1, 0, 1, 0. All 27,648 receiver samples matched the preceding producer plane. The age was 256 frames, or 5.333 ms.

The producer-to-receiver dependency was registered on the server before first publication in both cases. The driver added the receiver after the initial driver pass. By the first receiver callback, both receivers had two required dependencies and zero pending. All paired tee transfers preceded mixer reads, which preceded receiver callbacks. The [comparison code](../../tests/m3/internal/compare.py) checks those transfers against the complete planes. Buffer IDs identify slots that are reused. The samples establish age. The mixer received the already stale ID in case 8. It did not independently introduce the offset.

### Source correspondence

The [port negotiation path](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-port.c#L2174-L2205) sets up buffers and I/O before invoking the data-loop operation that [adds the port](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-port.c#L1237-L1254). The [node process loop](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L1499-L1516) runs input mixers, then the filter, then registered output tees. The [filter](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/filter.c#L1011-L1095) preserves an outstanding HAVE_DATA buffer. The [normal tee](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-port.c#L289-L306) returns its input to NEED_DATA even with no peer. The [DSP mixer](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audiomixer/mixer-dsp.c#L780-L887) consumes the ID copied to its input. This analysis covers the normal synchronous tee only.

## Deterministic reduction

[Replay sources and instructions](../../tests/m3/internal/README.md#rebuild-and-replay) · [Recorded output](M3-slice-B-internals/replay.txt)

The offline test compiles the pristine upstream filter.c and impl-port.c from the SHA-256-checked 1.6.12 tarball. It directly exercises the native DSP helper, filter queue and publication path, port registration, mix attachment and normal tee. The harness supplies two synthetic buffer slots, a monotonic per-sample pattern and one consumer that acknowledges each forwarded ID. It drives the observed registration orders in a single thread. Logging is stubbed. No daemon, private fixture scheduling, Shoal DSP, external libpipewire or sleeps are needed at runtime.

| Order | I/O bound | Output list registration | Incorrect / 27,648 | Exact previous | Final queued | Exit |
| --- | --- | --- | ---: | ---: | ---: | ---: |
| early | Before processing | Before first pass | 0 | 0 | 0 | 0 |
| mid | During first callback | After first pass | 27,648 | 27,648 | 1 | 1 |
| split | Before processing | After first pass | 27,648 | 27,648 | 1 | 1 |

The split control changes only output list registration relative to early. This isolates the missed first forwarding pass as sufficient for sustained stale publication under these conditions. The first callback's missing I/O at scan time is a clue, not a necessary cause. The failing runs deliberately return nonzero under the unchanged zero-delay rule.

## Confidence and limits

- **Established for case 8.** The live trace links publication, backlog, forwarding, mixer consumption and every received sample. Pristine functions reproduce the effect when given that order. Private fixture scheduling can influence whether the timing window occurs. It is unnecessary for the resulting queue behavior.
- **Strong explanation for earlier sustained failures.** The [five previous captures](M3-slice-B-activation.md) share the first-receiver onset, one-block producer lead and previous-plane signature. They lack internal registration records. The [original two-rack latency failure](M3-slice-B-reliability.md) lacks even the first activation planes. A common mechanism is plausible and unproven for those runs. The transient 3,584-error churn observation remains unresolved.
- **Still unknown.** The replay imposes the interleaving. It does not reproduce a whole live graph on demand or prove the frequency on a stock daemon. It does not test hardware drivers, other versions, fan-out during a running stream, reliable ports or asynchronous links. Snapshot latency remained zero and no async flags were set. The trace does not certify absence of every transient scheduling change. The name and PID of the private core and mapped library paths were checked. Trace overhead can change timing.

## Options for owner review

1. **Preferred upstream direction.** Ask PipeWire maintainers to make output buffer availability, I/O binding and membership in the RT forwarding list coherent at a cycle boundary. Avoid exposing a publishable port before that cycle can service it. A solution must also cover reconfiguration, removal, existing peers, backpressure and reliable ports. This addresses the common layer but needs upstream review, regression coverage and release availability. The owner submitted [PipeWire issue #5667](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5667).
2. **Bounded client lifecycle experiment.** Investigate [PW_FILTER_FLAG_INACTIVE and pw_filter_set_active](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/filter.h) for newly created workers. Prepare links while inactive, then activate only if the supported API can establish readiness. This might avoid exposing an output on an already running node. Link negotiation may itself require activation. A registry sync or visible link alone gives no RT-list guarantee. External hot-patching can still create the same window. Deactivating an established rack would interrupt other routes. No supported workaround has been verified.
3. **Keep delivery bounded.** Retain independent workers and the strict live acceptance gate. Time-box one owner-approved lifecycle validation or an upstream candidate retest against this replay and the original signal suites. If neither is viable, explicitly defer affected live routing and review offline work separately. Preserve safety silence. A guessed fixed offset, blind buffer discard, startup sleep or callback-order heuristic would mis-handle aligned starts.

The callback-only watchdog and generic Filter results remain accepted. No production code, desktop audio state, system package, service or Slice C work changed. This investigation used focused probes and offline verification, with no broad regression rerun.
