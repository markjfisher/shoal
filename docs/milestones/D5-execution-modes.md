# D5 review · Process isolation and scheduling isolation

21 December 2026 · Approved future direction · no mode implementation · [Continuation criteria](D5-continuation.md) · [Failed campaign](../reports/D5-steady.md)

**Approved direction.** Keep the independent supervised rack process. Default to synchronous processing for bounded workloads. Offer a future explicit execution choice at a rack boundary, with the latency cost visible before activation. Evaluate PipeWire's native async scheduling first for a fixed pipeline. Reserve a separate bounded, buffered execution option for workloads that need more time or a different block size. No mode change, new allowance or live sign-off is implied. D5 remains failed and ordinary native activation remains safety-muted.

## What the 34 events establish

I checked the [archived observations](../reports/D5-steady/evidence.tar.xz), member `shared-1024-callback-1.json.gz`, against the 1.6.12 tag matching installed libpipewire. The [fixture](../../tests/d5/driver.h) records driver starts, completions and incomplete notifications separately. Times below are milliseconds from signal injection. The injection timestamp precedes the actual stall.

| Time | Driver 14, 48 kHz /1,024 |
|---:|---|
| −16.646 to −16.589 | Last clean start and completion before injection |
| +4.690 | First cycle that did not finish normally |
| +26.021 through +730.021 | 34 consecutive incomplete notifications, each followed by completion and a new start |
| +744.669 to +744.747 | Victim links paused, driver completed at +744.690, both links removed before the next tick |
| +745.616 | Harness observed watchdog quarantine and reap |
| +751.355 | Next cycle started and finished normally |

**Expected consequence of synchronous membership, with strong evidence for this incident.** The [scheduler](https://docs.pipewire.org/page_scheduling.html) counts synchronous followers toward graph completion. A callback that never returns cannot signal its dependent receiver or discharge its own obligation. Other runnable branches may still finish. At the next driver-ready event, [1.6.12 checks the prior activation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L2096-L2120), reports an unfinished graph in this state and runs recovery. [Driver processing emits completion](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L1532-L1543) even in that recovery path. Consequently 100 starts and 100 completions can coexist with 34 misses.

The interval from the first affected start to link pause spans 34.69 periods of 21.333 ms. Thirty-four following ticks found the dependency outstanding. The last cycle completed during removal. This explains the count more precisely than dividing watchdog response time by the period. The trace lacks individual pending counters. It supports the mechanism without proving the victim was the only late participant at every tick.

[Survivor and witness](../reports/D5-steady/shared-1024-callback-1.log) each matched 100,352 samples across the scored window. Both continued receiving callbacks during the stall. Their link serials survived. The affected receiver lost coverage after 44,032 checked samples. Process containment and explicit restart were demonstrated here. Unrelated branch continuity was observed. **Whole-graph deadline isolation failed.** Zero per-node xrun deltas do not cancel driver evidence. This experiment stalled the callback directly, independently of any particular plugin.

## What an execution choice could promise

A synchronous consumer cannot receive a correct current-block answer from an indefinitely stalled processor. If the graph requires that answer for completion, process separation alone cannot guarantee the deadline. The observed combination of uninterrupted independent audio and missed shared deadlines is possible. A dependable guarantee of both zero added transport delay and no shared scheduling impact from arbitrary unbounded code is unavailable under this contract. A same-cycle timeout can substitute silence only by giving up the required result and reserving time for fallback. It cannot recover lost computation. No finite queue sustains an infinite stall.

| Future choice | Appropriate workloads | Consequences |
|---|---|---|
| **Synchronous** · default | Live monitoring, bounded mixing and processors that reliably meet the remaining graph budget | No intentional extra transport block. A hung participant can leave cycles incomplete until removal. Keep watchdog, quarantine, explicit recovery and fault reporting. Retaining this as the only mode is simplest but leaves the current stall gate unmet. |
| **PipeWire async rack** · first isolation candidate | Interactive effects that can accept fixed link delay and normally sustain one block per period | Retains the native node and one worker per rack. Removes the worker from synchronous completion dependencies when negotiated. Costs pipeline latency and requires verified buffer ownership, freshness and fault behaviour. No configurable multi-period backlog or guarantee of timely valid output. |
| **Buffered processing boundary** · separate future design | Variable-cost inference, batch DSP, larger blocks or external processing | A small real-time endpoint exchanges generation-tagged, timestamped blocks with a separately supervised compute process through bounded preallocated queues. Never waits for plugin code. Declares a fixed delivery offset and signals missed results. More memory, lifecycle complexity and latency, but can absorb bounded jitter and preserve endpoint presence during compute failure. |

### Native async specifics

[PipeWire scheduling](https://docs.pipewire.org/page_scheduling.html) and [the driver pending count](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L2150-L2166) separate triggering from waiting for completion. Async followers can run alongside peers. They still share CPU, memory and system scheduling. Keep process containment. A blocked async node can still miss its own work. The two alternating I/O slots require at least two negotiated buffers. They do not constitute an arbitrary-depth FIFO.

- Request `node.async` for a non-driver rack. Verify effective node state, both ports' support, [actual link.async](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L1575-L1580), buffer negotiation and observed latency. [PW_FILTER_FLAG_ASYNC](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/filter.h#L105-L124) describes buffer access outside the callback. It is distinct from the scheduling property. [Dropping RT_PROCESS](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/filter.c#L1628-L1637) also changes loop placement and could block control handling.
- Budget **one quantum per ordinary async link**. A synchronous follower → async rack → synchronous follower normally crosses two such links, yielding 512 frames (10.67 ms) at /256 or 2,048 frames (42.67 ms) at /1,024. Count shared links once. Direct driver outputs are exceptional. [Port latency propagation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-port.c#L1842-L1884) accounts for driver relationships and [I/O selection](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L806-L829) has a reliable-driver exception. Check both directions after relinking, driver or quantum changes. Do not double-count these costs in processor latency.
- This is a source-based forecast. No async behaviour was tested. Before offering it, prove actual age, starvation behaviour and post-stall buffer safety. An indefinitely blocked callback cannot itself supply safety silence. If stale output or safe removal cannot be excluded, require an independently responsive boundary for that guarantee. Refuse unsupported isolation requests explicitly.

## Public workload model

**Signal latency** is the delay inherent in a processor's output, reported in frames and verified separately where possible. A cheap lookahead processor may delay audio substantially. **Execution time** is elapsed work per invocation, including tails and stalls. A zero-latency plugin can exhaust the deadline. **Throughput** is sustained completed frames per second. A serial worker taking 7 ms for every 256 frames delivers about 36,600 frames/s, insufficient for 48 kHz. Extra buffering only postpones failure. Larger batches help only if they improve throughput. Preserve offline rendering for slower workloads.

Start with an explicit, persisted **per-rack policy** and show requested versus effective mode, added frames/ms, plugin-reported delay, measured cost and underruns separately. Keep nested processors in their containing execution context by default. Users can isolate an expensive branch by making it an independently routed rack. Later, allow an explicit internal boundary around a processor or subgraph when justified. Per-plugin scheduling by default would multiply crossings and complicate state, automation and reconvergent paths. Warn about unequal or unknown parallel-path delay. No automatic compensation, mode switching or implicit fallback.

All modes require bounded resource use, validated planes and finite output, render-progress and control watchdogs, generation-safe edits, metering and reclamation, independent ownership checks, durable pauses and explicit recovery. Reject late or obsolete results. Silence or remove failed output without dry microphone exposure or replay. Report every lost block. A future buffered contract must define queue capacity, overload, parameter application time and feedback age. Review consequential mode changes before rebuilding a running boundary.

## Separate unresolved failures

- **/256 activation and delivery.** In the edit and asymmetric child traces, main-link ACTIVE preceded the next driver start by 1.563 and 1.723 µs respectively. Both receivers began at source ordinal two where ordinal one was owed. Both had an incomplete cycle. The first preceded editing, the second used the B child host. This supports a first-cycle readiness question. ACTIVE alone does not establish which internal scheduling dependencies were ready. Neither intentional async delay nor a specific upstream defect is established. Preserve unshifted failures. The 15-channel child case separately missed a deadline with correct PCM. No transfer of cause from #5667, #5672 or #5673.
- **C4 teardown.** The [residual test](../../tests/m3/c4.py#L567-L601) verified compensation uncertainty, durable pauses and external cleanup before [stop --release returned stale status 3](../reports/D5-steady/c4-muted.log). This is a failed control-plane regression with a conservative refusal. The available log does not identify which expectation component changed. It establishes neither routing corruption nor a scheduling fault. Preserve the guard and capture both revisions and intervening observations if later authorized.

**Review boundary.** Keep the synchronous zero-extra-delay oracle and every existing acceptance gate. Any future mode needs a separately approved, predeclared latency contract and matched controls from the first eligible sample, including missing, duplicated, displaced and stale audio, graph deadlines, unrelated signal continuity and isolated recovery. No retrospective offsets or reclassification of failed runs.

[Prospective synchronous containment contract](D5-synchronous.md) · [Subsequent activation and cleanup investigation](../reports/D5-activation.md)
