# M3 Slice B · Where signal age first changes

19 December 2026 · [Previous investigation](M3-slice-B-reliability.md) · [Per-start results](M3-slice-B-activation/matrix.jsonl) · [Standalone package and raw captures](M3-slice-B-activation/private-case.tar.xz)

**Keep Slice B open.** Five independent graph starts delivered the preceding quantum from the receiver's first callback onward. Four failures occurred between the second rack's output and its receiver (4 → 7). One occurred between a single rack and its receiver (5 → 8). Source samples, upstream transfers and the processing arithmetic were correct. The fault is localized to delivery across the final edge. The internal mechanism remains unknown. No corrective change or latency allowance was introduced.

The prior [sustained failure](M3-slice-B-reliability/latency.jsonl) had the same receiver signature. It lacked intermediate traces, so its particular failing edge cannot be established retrospectively. The [transient churn anomaly](M3-slice-B/churn.jsonl#L1) also remains unexplained. Neither prior record was changed.

## First differing planes

Each fresh private M0 daemon ran the existing four paths at 48 kHz / 256 frames with a separate process per filter. The source fed a direct receiver, two single-rack branches and a two-rack branch. Each rack multiplies by −0.5. Source payload and impulses are deterministic functions of the absolute driver position. The decoder independently verifies the source, recomputes each output from its captured input and checks the entire input plane against the producer at the **same** frame. A previous-block classification requires exact agreement with the preceding producer plane.

| Start | First differing edge | Receiver's first frame | Exact previous planes / received |
| --- | --- | ---: | ---: |
| ordinary-5-rust | 4 → 7 | 25,751,004,815 | 109/109 |
| quiet-7-c | 5 → 8 | 25,755,756,900 | 108/108 |
| quiet-18-c | 4 → 7 | 25,757,944,829 | 109/109 |
| load-10-dsp | 4 → 7 | 25,760,443,976 | 109/109 |
| load-15-c | 4 → 7 | 25,761,381,985 | 109/109 |

In ordinary-5-rust, the second rack produced its first block at 25,751,004,559. At 25,751,004,815, source → rack 3 → rack 4 were current. Rack 4 finished its callback 17.883 µs before receiver 7 entered. Receiver 7 nonetheless read rack 4's entire first output, including both startup fades. The offset persisted across all 109 captured blocks. The other receivers stayed current. Across the five failures, all 544 affected blocks (139,264 sample slots) matched the preceding producer plane. No observed delay began midway through continuous processing. The short windows cover about 0.58 seconds per receiver and cannot exclude later onset elsewhere.

**Activation timing is informative but insufficient.** Among 432 final rack edges, 420 first supplied and received an output at the same frame. All were aligned. On 12 edges the producer supplied an output one quantum earlier than the first receiver callback. Five stayed behind and seven were current. The archive includes load-13-dsp as a clean comparison to load-10-dsp. Both showed the same initial lead, output identity sequence 2, 3, 2, 3 and first receiver token 1. A timing-only rule to discard the first block could damage correct starts.

## Environment and controlled comparison

[All 144 trials](M3-slice-B-activation/matrix.jsonl) used PipeWire 1.6.12 with a private synthetic driver, no desktop socket or policy manager, and 24 logical CPUs available. Callback scheduling returned 0x40000000 (SCHED_OTHER with RESET_ON_FORK), with no FIFO or RR scheduling. This describes the measured client callback threads. Desktop services were left untouched.

| Condition | Rust + explicit | Pure C + explicit | C + DSP helper | Median host CPU busy | Median 1 min load | Median CPU pressure per trial |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Ordinary, uncoordinated | 1/12 | 0/12 | 0/12 | 2.03% | 0.21 | 981 µs |
| Coordinated quiet interval | 0/18 | 2/18 | 0/18 | 2.26% | 0.30 | 1,044 µs |
| Six concurrent CPU loops | 0/18 | 1/18 | 1/18 | 27.92% | 3.54 | 1,278 µs |

Cells show failed starts over attempted starts. The quiet interval was requested from the owner and timed separately. Playback state was not independently monitored. Loaded trials ran after releasing the quiet interval and added six unpinned CPU competitors. The runner sampled aggregate /proc/stat busy time excluding idle and iowait, initial load average and change in /proc/pressure/cpu some total across each fixture. The load average includes earlier activity. These were sequential batches with interleaved implementations, small counts and shared host resources. Equal 2/54 failure counts give no evidence to blame ordinary desktop use or to claim independence from load. Normal desktop use remains required.

## What the comparisons exclude

- **Rust and FFI.** The instrumented C adapter calls the accepted Rust renderer. The C-only explicit variant uses the same buffer calls and scratch planes. Its first exploratory batch used fixed gain. Both controlled batches included the 240-frame fade, computed by direct fraction in C and accumulated steps in Rust. The decoder models each separately, including float rounding. No rack output disagreed with its input transformation. The C failures show that Rust and FFI are unnecessary for this symptom.
- **Shoal queue handling.** The helper-only variant uses pw_filter_get_dsp_buffer on source, processors and receivers, with constant gain and no Rust linkage. Its loaded failure removes Shoal's explicit queue handling as a necessary cause. The [upstream helper](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/filter.c#L2055-L2077) still uses PipeWire's own buffer queues. The [native process sequence](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/filter.c#L1011-L1097) separates client work from subsequent publication. A successful queue return does not prove which block the consumer received.
- **Negotiation and scheduling.** All snapshots at about 250 ms showed active links, running nodes, F32P ports, zero latency fields in both directions, empty ProcessLatency and no true node.async or link.async. Offered AsyncBuffers capability alone does not establish asynchronous operation. Across 126,770 same-position dependencies there were zero tick disagreements or callback-order inversions. No reported xruns or frame gaps occurred. Sequential disarming left 49 final consumer records without simultaneous producer data. These were separately checked against the absolute signal, including two previous-block matches. The graph snapshot cannot exclude transient negotiation at activation.
- **Buffers.** In the four explicit failures, both sides had bound I/O at first transfer. The output queue succeeded with offset 0, 1,024 bytes, stride 4, capacity 32,768 and flags 0. The receiver presented matching chunk geometry. All five affected pairs were streaming with unchanged state epoch 3 and clock flags 0. Buffer identifiers are local to an endpoint. The helper exposes plane identity and call timing only. Its zero metadata fields mean unavailable. The probes cannot see the server's queue contents, internal mixer decisions or exact dependency installation instant.

## Reproduction and evidence

[Build and run](../../tests/m3/README.md#first-edge-investigation) · [Standalone instructions](../../tests/m3/standalone/README.md) · [Reduction counts](M3-slice-B-activation/reduction.jsonl)

The [package](M3-slice-B-activation/private-case.tar.xz) contains the C-only fixture, a smaller stock-daemon experiment and a nested captures.tar.xz with the five failures and one aligned control. Extract it into an empty directory and follow tests/m3/standalone/README.md. The full fixture needs no Rust build. I verified both C builds in the extracted tree with one fresh smoke start each. Offline decoding returned status 1 as required and reproduced all six recorded summaries exactly.

The [diagnostic hook](../../tests/m3/age.h) preallocates 512 records per endpoint (1,179,648 bytes). Recording begins at first callback. A rolling history retains pre-trigger data and up to 256 subsequent callbacks. The raw trigger can fire on a valid fade. All measured windows fit from activation. The callback copies planes, clock and state data into owned storage. The control side freezes recording and waits on the data loop before writing. Output evidence comes from the samples supplied to the mapping. It cannot observe later changes to that memory. The [decoder](../../tests/m3/age.py) preserves wrong samples as failures, including during startup.

The smaller comparison used a stock private pipewire process and native helper clients with a simpler clock signal. Each receiver checked 128 blocks. No error appeared in 48 cold single-branch starts, 48 with a direct branch started first, 24 four-branch starts, 24 with receivers registered first, 24 with two gains per branch or 16 with overlapping link requests. Only four of 448 final edges showed the one-block activation lead. The reduction is useful for comparison but has **not** independently reproduced the failure. The full fixture and stock reduction differ in daemon configuration, other nodes, timing, client instrumentation and signal. This evidence cannot assign a PipeWire implementation defect.

## Decision

Retain the approved per-rack worker model and zero-delay gate. No production changes, graph experiments on the desktop, long suite reruns or Slice C work were undertaken. The focused native builds, formatting checks, package smoke checks and offline replay completed. The signal verdict remains **failed**. The most discriminating next step for review is to trace the first output publication, mixer consumption and receiver scheduling dependency inside a private instrumented PipeWire build, comparing failing and aligned starts with the same one-quantum lead. No such upstream modification was made.
