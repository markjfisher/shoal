# M3 Slice B · Audio reliability investigation

19 December 2026 · [Original evidence](M3-slice-B.md) · [Reproduction instructions](../../tests/m3/README.md#reliability-investigation)

**Hold final Slice B acceptance.** Retain the approved independently supervised native workers. The original transient corruption did not recur. A separate required latency regression **failed** with a sustained, exactly one-quantum-old signal. There is no established common cause or corrective fix. I recommend keeping service integration blocked pending owner review.

## Reconstructing the original failure

The [preserved failure](M3-slice-B/churn.jsonl#L1) was cycle 3 (zero-based), no policy, child workers, all six source lanes connected. The receiver began at frame 25,557,503,074. Over 22 callbacks only lane 0 had anomalous markers. The correct impulse at 25,557,504,000 in block 3 appeared again in block 4. The expected impulse at 25,557,508,096 in block 19 arrived at 25,557,508,352 in block 20. The original 3,584 mismatches count sample slots across all eight receiver lanes. Neither their locations nor the intermediate planes were saved.

[Counterexamples](M3-slice-B-reliability/oracle.jsonl) substitute the previous wet quantum on lane 0. Both blocks 4–14 plus 19–21 and blocks 4–15 plus 19–20 reproduce the exact markers, count and peak error of 0.48828125. A continuous offset from block 4 through 21 produces 4,608 errors. Fourteen consecutive blocks cannot span blocks 4 and 20. These simulations demonstrate why the totals alone cannot identify a buffer, failure pattern or responsible component.

## Idle, wake and churn at 48 kHz / 256 frames

Before editing, three ten-cycle runs of the original no-policy child case passed. The [traced matrix](M3-slice-B-reliability/matrix.jsonl) below counts failed windows over attempts. Each cell used its own private M0 server, sequentially. The fixture load used a second private daemon, nine workers and 15 active channels. Each companion endpoint advanced by 2,446–3,033 blocks depending on the run. CPU load used one busy process per allowed CPU on the restricted pair. Affinity applied only to that experiment's process tree.

| Condition | Direct | In-process | Child per rack |
| --- | ---: | ---: | ---: |
| Alone, 24 CPUs available | 0/20 | 0/20 | 0/20 |
| Concurrent private fixture | 0/20 | 0/20 | 0/20 |
| Restricted to CPUs 0 and 1 | 0/20 | 0/20 | 0/20 |
| Restricted with CPU load | 0/20 | 0/20 | 0/20 |
| Restricted with both loads | 0/20 | 0/20 | 0/20 |

The original seed 814, shuffled link ordering, alternating missing middle channel, idle checks and post-wake measurement timing are retained. Both processing configurations use 1×1, 2×2 and 3×5 filters with independent PipeWire connections. Direct omits the racks and two extra silent outputs. The measured interval lasts about 120 ms after settling and warm-up. It excludes link creation, initial wake and teardown. Windows within a batch share graph history. Tracing adds work and may change timing. These counts cannot bound the production failure rate.

Across 300 windows the offline decoder checked 149,670 channel blocks including 12,670,464 receiver sample slots. There were zero incorrect samples, marker/count disagreements with the live C checker, detected clock or state transitions, gaps, overruns or reported xruns. Across 29,238 shared-position producer/consumer comparisons, driver timestamps agreed and no consumer finished reading before producer entry. The longest callback took 2.025 ms and the longest entry interval was 7.364 ms, both in the restricted child run. A 5.333 ms period allows variable entry spacing while clock positions remain contiguous.

## A separate failed latency gate

The [complete regression log](M3-slice-B-reliability/latency.jsonl) retains all four configurations. Both 1,024-frame cases and local 256 passed. In the child 256 case, direct and both parallel single-rack receivers stayed aligned. Receiver 7 on path 0 → 3 → 4 → 7 failed the original zero-delay assertion. Every one of 100 scored impulses was 256 frames late (5.333 ms). **All 435,712 samples in 1,702 blocks matched the previous quantum exactly** at the expected two-stage gain of +0.25. This started at the first measured frame, 25,682,285,273. Peak error was 0.28125. No missing buffers, gaps, clock changes, faults, deadline misses, link changes or xruns were reported. Advertised latency was zero and the test checked synchronous links.

For all 106 common marker-clock stamps, callback entries followed source → first rack → second rack → receiver. Entry times measure work scheduled for a clock position, independent of the actual impulse in the data. The median source-to-receiver interval of 33.012 µs therefore cannot establish payload freshness. The full-sample previous-block match rules out a simple marker indexing error as the sole explanation. This run lacked intermediate samples. Buffer delivery, host queue handling and synchronization across activation remain open possibilities. There is no evidence here that identifies a particular faulty edge or justifies adding a tolerance, changing classification or changing worker placement.

## What the new diagnostics can distinguish

- The private [host](../../tests/m3/host.c) and [trace format](../../tests/m3/trace.h) bound capture to 40 blocks of 256 frames, up to eight inputs and eight outputs, 657,920 bytes per traced endpoint. The control side allocates and clears storage, then serializes after a data-loop barrier. The callback copies samples and records position at entry and exit, driver ID/time/flags, state change counter, input validity and monotonic timing. It retains no mapped pointer. The original matrix sampled the freshly written output mapping. The final probe copies the same outgoing scratch data to avoid reading potentially write-only mappings. It cannot verify subsequent server delivery by itself.
- The [runner](../../tests/m3/reliability.py) saves window samples, patch order and counters before the original signal assertions. A failed scored window counts against the batch and leaves a FAILED marker. Setup failures can stop collection before usable traces exist. The [decoder](../../tests/m3/decode.py) reconstructs channel origins from actual requested edges, with a separate Python implementation of the clock-indexed signal. It checks both sides of a rack and compares receiver mismatches and impulse lists with the live checker. Unavailable inputs appear as zero in traces with mask bits clear. The original missing-buffer checks remain mandatory.
- Equality with the preceding captured channel block and equality with the expected previous quantum are separate tests. A stream that stays one quantum behind can have only one literal repeated block. [Synthetic controls](../../tests/m3/oracle.py) exercise this distinction, wrong lane, gain, silence, ±1/256/512 frame offsets, state change, moving clock and disagreement with a deliberately incorrect live count. The tests share the specified clock and signal model. They cannot rule out a shared clock assumption or reconstruct a scheduling transition before capture.

## Responsive control with a blocked render thread

[Ten interventions and matched healthy controls](M3-slice-B-reliability/callback.jsonl) used two independent active paths sharing driver 14. The fixture deliberately parks only the victim callback for up to three seconds. It verifies entry, requires two successful control replies 150 ms apart with identical callback counts, confirms the parked state again, then kills and reaps the victim. A control timeout cannot satisfy this case. Times below start at fault request.

| Frames | Detected | Max detection ms | Max reap ms | Max disappearance ms | Unrelated samples |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1,024 | 5/5 | 170.980 | 172.068 | 189.948 | 223,232 |
| 256 | 5/5 | 154.344 | 155.450 | 171.946 | 222,976 |

All 446,208 unrelated samples were correct. No unrelated gaps, reported xruns, deadline failures or link identity changes occurred. The victim's downstream receiver had one discontinuity per trial, with longest intervals of 172.27–174.12 ms and 156.46–157.95 ms respectively. No unexpected nonzero output or dry bypass was detected. This validates the experimental watchdog on the private driver. Process separation alone cannot guarantee scheduling isolation on hardware.

## Generic Filter candidate

[Inventory and patching log](M3-slice-B-reliability/generic.log) · [Wayland screenshot](M3-slice-B-reliability/generic.png)

With private WirePlumber policy and headless Sway, [the QA test](../../tests/m3/generic.py) checked Shoal's inventory class, serials, names, directions and typed audio ports. It used two real canvas cable gestures through the mono Filter and compared the preview, confirmed owned links and private PipeWire port IDs. All 51,968 receiver samples matched the wet signal. Both temporary links disappeared on GUI exit, with defaults unchanged. Long machine names clip on the canvas and the description is generic. This supports representation and temporary routing. Managed identity, other desktop policies and production adoption remain open. No classification default changed.

## Regression accounting and decision

- [Focused regression results and original failure traceback](M3-slice-B-reliability/regressions.txt) cover boundaries (60 cycles across standard without policy, standard with policy and generic with policy), fault injection and recovery, 100 control-thread reclamations and sanitizer checks. These passed. The required latency test failed as described above. No existing threshold was adjusted.
- [Original isolation trials](M3-slice-B-reliability/reliability-isolation.jsonl) passed 20/20 kills and whole-process stalls with 1,133,824 correct unrelated samples. The additional callback-only test is separate.
- Following the latency failure, the [short serial probe](../../tests/m3/serial.py) reused the four-path graph with fresh servers at 256 frames. [Twenty child and twenty local starts](M3-slice-B-reliability/serial.jsonl) gave zero bad windows. Offline comparison of every mono input and output against its expected gain and clock found no differing edge. These 120 ms windows do not replace the nine-second latency assertions. A [final four-cycle child smoke check](M3-slice-B-reliability/final.jsonl) also passed with scratch-based tracing.
- This focused run excluded the long steady matrix and unrelated M0–M2 suites. Raw successful captures stay under ignored target/m3b. The committed logs preserve the full new latency failure, decoded group counts and watchdog evidence. The original failed churn evidence remains unchanged.

**Owner decision requested.** The original symptom remains unexplained. The new failure demonstrates a real disagreement between delivered signal age and the common clock in the test graph. I recommend a further bounded B investigation before accepting the latency gate. Capture from activation through the first mismatch with a rolling pre-trigger history of buffer queue/dequeue sequence, clock and plane content on the serial edges. Require evidence of where the age changes before selecting a fix. Keep the current architecture, strict signal assertions and fail-closed behavior. No production service, renderer, UI or Slice C changes were made.
