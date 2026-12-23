# Latency measurement and rack compensation

**Proposed for review** · [Roadmap](../roadmap.md) · [R04, R06 and R10](../../PROJECT.md#3-product-requirements)

Align signals where Shoal combines them inside a rack. Keep independent monitoring, recording and playback paths at their own latency. Measure a complete route separately, on demand.

## What the user sees

| Reading | Meaning and location |
| --- | --- |
| Processing time | Performance retains worker render time, peak, late blocks and xruns. Compare elapsed work with the cycle budget. Faster computation alone does not move samples earlier. |
| Reported plugin latency | Inspector shows the active instance’s algorithmic delay in frames and milliseconds, its source and any override. Mark scan values as initial estimates. |
| Scheduling latency | Performance shows negotiated rate, quantum and known buffering or scheduling offsets on the selected route. Label estimates and missing data. At 48 kHz, 1,024 frames allow 21.33 ms per cycle. Do not charge one cycle per node. |
| Measured end-to-end latency | **Performance → Measure path** shows elapsed frames and milliseconds between named injection and observation points, with measurement spread and clock context. |

**Example.** A vocal splits to a direct send and two serial effects reporting 96 and 32 frames. At their sum, **Sends** shows direct **+128 frames (2.67 ms at 48 kHz)**, effects **+0**, total **128**. A separate direct headphone output stays at zero added delay. The graph marks compensated joins. Selecting one shows each incoming total, applied correction and resulting output total.

## Implementation approach

1. **Collect live reports (R10).** Extend existing worker feedback with processor ID, instance generation, rate, report source and validity. Use the same feed for the Inspector and compiler. Track changes without an open GUI or enabled meters.

   | Format | Change handling |
   | --- | --- |
   | LADSPA | Sample recognised latency output controls after processing. Mark conventional reports as inferred. Allow explicit mapping of a frame-valued control when ambiguous. |
   | LV2 | Follow the [designated latency output](https://lv2plug.in/ns/lv2core#latency) and legacy reportsLatency flag, including changes after a run. |
   | VST3 | Separate [latency notification](../../vendor/pluginterfaces/vst/ivsteditcontroller.h) from reload and I/O changes. Quiesce processing, deactivate and reactivate the instance, then refresh getLatencySamples. |
   | CLAP | Implement [host latency notifications](../../vendor/clap/ext/latency.h), service active restart requests and read latency after activation. |

   Queue lifecycle work to the worker main thread. Fade affected audio during required restarts. Refresh after preset, state, rate or graph changes. Reject invalid or stale reports. Missing reports remain **Unknown**. A plugin that never reports latency needs manual input. Never add CPU time, scheduling estimates or loopback results to this plan.

2. **Compile the timing plan (R04, R06).** Replace the Sends-only estimate with one calculation in the existing network compiler and mixer preparation. Start each rack input at zero relative to its incoming block. Propagate per-pin arrivals in execution order. Add serial delays, copy at splits and carry incoming offsets into nested racks and individual output totals back out. Count each stage once.

   At each cable sum, mixer return, grouped main input, output sum or dry/wet blend, delay each contributing edge by the latest arrival minus its own arrival. Keep bypass aligned for transitions. Exclude disconnected pins. Preserve declared stereo relationships without aligning every rack output. Keep auxiliary sidechains independent unless explicitly grouped. Apply delay after fan-out, only on the branch entering the join. Never change external links, device buffers or the global quantum.

   **Auto** is the proposed default. If an arrival is unknown, leave that join uncompensated, explain which input is unresolved and propagate uncertainty. Other joins still work. Allow a per-instance latency override including zero, a manual delay per incoming branch, or **Off** per join for intentional offsets. Include manual delays in downstream totals. Mark deliberately unequal sums as mixed timing. Show the reported value alongside overrides. Save only explicit choices using stable IDs in sessions and reusable racks. Reset restores Auto. Opening older files requires no rewrite.

3. **Apply safely (R04).** Coalesce reports, compile off the audio thread and preallocate bounded per-edge delay buffers. Publish a generation-checked plan through the existing block-boundary swap. Preserve unaffected DSP and delay history, prime new buffers and crossfade changed taps. Retire storage off-thread. Show pending versus applied values until settled. If limits are exceeded, flag the affected join as unaligned and explain why. Never silently truncate a delay or allocate, lock or log in the callback.

4. **Measure independently (R10).** Preview the selected path and obtain explicit confirmation before injecting a low-level probe. Use temporary endpoints, timestamp the reference and return against a shared clock and correlate repeated captures off-thread. Report confidence, rate, quantum and endpoints. Hardware round-trip requires a physical return. Never infer one-way latency by halving it. Reject ambiguous peaks, xruns or clock and route changes. Remove temporary resources on completion, cancellation or failure. Measurements never change compensation or saved routing.

## Focused acceptance

- Exercise one changing report per format, including a required restart. Verify stale reports are ignored, valid zero differs from unknown and ordinary edits retain the processor instance.
- Render impulses through the example, a nested parallel branch, stereo mixer sends and dry/bypass transitions at different block sizes. After settling, aligned impulses land on the same sample and the independent output stays unchanged.
- Verify unknown, invalid and over-budget cases, manual correction, Off, reset and session recall. Confirm the displayed applied delay matches rendered samples with the GUI closed and reopened.
- Check live changes for bounded transitions, no callback allocations and no unrelated rack interruption. Compare existing timing and xrun counters before and after.
- Recover a known digital loop delay within one frame. Cancel a probe and reject an ambiguous return without leaving links or changing the session.

**Review decision.** Enable Auto for existing and new racks wherever all contributing delays are known. This can change an existing parallel mix. Keep manual opt-out local to the join. One integrated studio kit follows approval. System-wide automatic alignment and the plugin laboratory remain outside this delivery.
