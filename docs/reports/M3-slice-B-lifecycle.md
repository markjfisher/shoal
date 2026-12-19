# M3 Slice B · Inactive filter lifecycle

19 December 2026 · PipeWire 1.6.12 · [Submitted upstream issue #5667](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5667) · [Prior mechanism and standalone reproduction](M3-slice-B-internals.md)

**Keep the zero-delay gate open.** Inactive construction let us assemble a graph before processing. All 12 inactive cases passed the complete signal test. The ordinary lifecycle also delivered current samples on every initial start and hot attachment. Neither reproduced the sustained delay here, so the difference in pass counts cannot establish a fix. The client has no demonstrated way to wait for the first real-time forwarding pass before allowing production.

## What the client can observe

1. Create the filter with [PW_FILTER_FLAG_INACTIVE](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/filter.h#L99-L108), publish its ports and request links. Across 24 ordinary inactive snapshots (cold and replacement), the filter was PAUSED with zero process calls. All incident links were INIT with no format. No buffers or buffer I/O bindings were observed. Waiting here for negotiation would deadlock the sequence. [Link preparation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L984-L1005) stops at an inactive peer and [retries on activation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L1247-L1254).
2. Call [pw_filter_set_active(true)](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/filter.c#L1962-L1977) on the control loop. A zero return acknowledges the request. Negotiation and scheduling can now proceed together. Registry visibility, a core round trip, filter state, format, add_buffer and io_changed events provide useful progress observations. [Port setup](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-port.c#L2174-L2205) can bind buffers and I/O before adding the output to real-time forwarding. None of these observations proves that a particular producer block was forwarded. Even active links and matching callback clocks require independent sample verification.
3. For a new destination on a running rack, deactivating the filter affects the whole node. We left it running and linked the second declared output. Inactive construction offers no per-port activation barrier here.

We also tried negotiating outputs while an active filter had no driving input. In exploratory checks the default [link factory](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-link-factory.c#L495-L500) [filtered the passive request](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-link-factory.c#L634-L637) from pw-link -P and explicit link properties. We left daemon policy alone. Using [cooperating node directions](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L1566-L1574) (out and in) produced verified passive links. [Runnable state can propagate](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/context.c#L1115-L1207) across such links.

The passive variants required allocated buffers and a bound I/O area on each staged output, PAUSED F32P passive links, a PAUSED filter and zero callbacks before attaching the driving input. This is a snapshot guard. It cannot prevent an earlier or concurrent start.

## Bounded comparison

34 independent private M0 graphs, 48 kHz / 256 frames, stock library and daemon. Each used a live source (0), direct receiver (3) and independent Rust rack (4 → 5) on the same driver. Target worker 2 mapped one input to two declared outputs at −0.5. The primary receiver (1) ran for at least 16 callbacks before the second destination (6) was linked. After at least 24 more callbacks on 6 we ended the original worker trace, killed only that worker, verified removal and explicitly recreated it and its routes. Node serials changed even when numeric IDs repeated (28/34). There was no automatic bypass or retry.

| Lifecycle | Cold start and hot attach | Recovery | Complete cases |
|---|---|---|---|
| Active, input first then output | 12/12 current | 12/12 current | 11/12, one termination boundary error |
| Inactive, request all intended links then activate | 12/12 current | 12/12 current | 12/12 |
| Passive destinations reused | 2/2 current | 2 refused | 0/2 |
| Passive helpers reused on both outputs, ordinary destinations added live | 2/2 current | 2 refused | 0/2 |
| Fresh passive helpers per generation | 4/4 current | 4 current, 2 short | 2/4 |
| Fresh helpers, delivery-counted repeat | 2/2 current | 2/2 current | 2/2 |

**Signal test.** Independent Python regeneration uses driver position, the signed source sequence, a 240-frame startup ramp per worker and float32 rounding. We check the first available block onward, including each delivered block around shutdown. An exact previous-block match remains an error. Missing input callbacks are recorded separately while disconnected. We check live omissions against captured producer masks. The original producer trace ends before SIGKILL, limiting attribution in that interval. No startup delay, discarded prefix, shift or latency allowance was applied. Completed recoveries showed synchronous nodes and links, empty ProcessLatency and zero advertised port latency.

- Active primary output planes preceded the first receiver block by one, two or three cycles in 4, 5 and 3 starts respectively. All first received blocks were current. Inactive starts aligned the first sent and received frames on the primary, hot and both replacement edges. All 415,744 inactive destination samples matched.
- In **08-active**, both receivers delivered one all-zero block at frame 26159387989, one quantum after the final recorded producer frame 26159387733. All 512 sample errors count. This followed the hot snapshot. We lack a sample-clock timestamp for the kill and cannot place the block definitively relative to it. We saw neither a previous-quantum replay nor dry passthrough.
- Reusing passive receivers or helpers allowed three callbacks on each replacement before the input was attached. The worker emitted silence. We refused the input connection and retained all mismatch counters. In the helper cases the real receivers had deliberately not been relinked when the guard failed, explaining their missing_live counts.
- Fresh helpers passed the guard six times. Two original recordings contained only 15 recovery blocks per real receiver against the minimum 16. Disconnected callbacks had counted toward the capture window. The updated controller waits for 32 actual input deliveries per receiver after the pre-recovery snapshot, regardless of content. Both repeats captured 41 recovery blocks per receiver. The decoder and minimum remain unchanged. The short cases still fail.
- The primary link retained its serial during hot attachment. Direct and unrelated routes survived replacement with unchanged serials. All **958,976 direct** and **950,016 unrelated receiver** samples matched across all attempts. No reported xruns, control path clock gaps or observed dry exposure. These short runs do not establish a failure rate for general graphs.

## Evidence and decision

[Run and replay instructions](../../tests/m3/lifecycle/README.md) · [Raw planes and snapshots](M3-slice-B-lifecycle/signals.tar.xz) · [Main matrix](M3-slice-B-lifecycle/life-1.jsonl) · [Fresh helpers](M3-slice-B-lifecycle/life-fresh.jsonl) · [Window repeats](M3-slice-B-lifecycle/life-window.jsonl)

Offline replay reproduced every saved JSON record (batch exits 1, 1, 0). The earlier matched internal comparison also replayed unchanged. Ordinary host and C-only age builds, the M3 oracle and formatting checks passed. We limited regression work to these checks and the focused matrix. No production graph, package, service or worker architecture changes.

Retain one worker per rack. Inactive construction is useful for staging. Do not rely on it for freshness or adopt extra synthetic receivers per port. Those add visible graph objects, lifecycle and resource costs, depend on cooperative policy and still offer no ordering contract. This matrix exercised one target and a parallel control, not every serial topology or external client. The original transient churn observation remains separate and unexplained.

Track #5667. Require the paired ordering reproducer and independent live cold, serial, hot and restart checks on any candidate upstream fix in a private build. If development must continue sooner, seek a separate owner decision to allow offline control and lifecycle work with affected live activation disabled and the zero-delay criterion explicitly outstanding. Slice C remains on hold.
