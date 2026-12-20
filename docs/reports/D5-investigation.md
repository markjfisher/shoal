# D5 · Clock changes, continuity and policy replacement

20 December 2026 · [Original implementation and failures](M3-D5.md) · [Acceptance contract](../milestones/M3-D5.md) · [Evidence](D5-investigation/)

**Live acceptance remains failed.** The supervised native line result stands. A mixed LADSPA/LV2 chain also delivered exact samples to one direct receiver. Both microphone fan-out exercises failed. The /256 continuity failure remains open. A reproducible loss of service observation history has a bounded correction.

## 1. Voice stopped on a change of driver

Four sequential cases, one attempt each. Each used a fresh verified private M0 audio fixture, the same recorded test input, 48 kHz /1,024, the same port and link order and no policy manager. The gain control uses the −0.5 matrix send. The mixed chain uses the original two amplifiers, RNNoise and nested weighted returns. No injected CPU load or concurrent B suite. The one-minute load averages recorded at capture were 0.99–1.17 on 24 logical CPUs. These were ordinary shared-machine observations without a reserved quiet period.

| DSP | Direct receiver | Add virtual microphone branches |
| --- | --- | --- |
| Gain | [144,384 exact samples](D5-investigation/gain-direct.log), 109,576 nonzero | [Failed on callback 2](D5-investigation/gain-fanout.json), 31,227,084,844 → 1,024 |
| Mixed | [145,408 exact samples](D5-investigation/mixed-direct.log), 142,048 nonzero | [Failed on callback 2](D5-investigation/mixed-fanout.json), 31,227,217,615 → 1,024 |

The [gain](D5-investigation/gain-direct.json) and [mixed](D5-investigation/mixed-direct.json) direct receivers joined one period after the generator. Every delivered sample was compared from its own clock position, with the original startup ramp and no shift. Both had zero observed xrun delta. The mixed peak hold was 1.910, above unity. These are test gains and a short signal check, with no claim about safe listening levels or actual algorithmic latency.

**Sequence shared by both failures**

1. Generator → rack starts on clock 14, `Private-Driver`. The rack has input 0 and no connected output buffer yet. Rendering succeeds. The direct link command completes.
2. During the command linking rack output to `mic_sink:input_FL`, generator and rack both receive clock 74, position 1,024. The fixture identifies 74 as the driver-capable [virtual source adapter](../../tests/m0/server.c#L121) named `mic_sink`. The rate remains 1/48,000 and duration 1,024. Clock timestamp, position and ID agree across the two clients. The second rack callback is 6.492 ms after the first for gain and 7.128 ms for mixed, respectively 252 and 378 µs **before** that link command returns. Neither monitor return nor Discord branch has been requested yet.
3. The generator rejects the changed position before dequeuing. Its zero output mask on that callback means unattempted. The rack's input and output masks are both 1, with borrowed-plane validation successful. The original position guard returns 24 **before** calling the renderer. The adapter zeros the writable output and latches the fault. The supervisor quarantines the worker. The [gain](D5-investigation/gain-fanout.log) and [mixed](D5-investigation/mixed-fanout.log) tests stop at the original fault assertion. Six link additions and subsequent rack link removals appear in each server audit.

**Finding.** A topology-driven clock reassignment is established for these reproductions. The two clocks have different frame origins. Subtracting their positions cannot measure dropped audio. The published clock change is consistent with a normal driver handoff. It provides no proof of continuous sample delivery across that handoff. Neither plugin execution nor a missing rack plane initiated these two stops. The original [exit 5 capture](M3-D5/voice.log) has a matching position pattern but lacks clock IDs and separate fault codes. Its exact cause cannot be proved retrospectively.

**Correction limited to classification.** The [adapter](../../src/service/worker/diagnostic.h) passes the clock ID to the [render guard](../../src/ladspa/native.rs). A rejected position with changed ID now reports 28, while 24 identifies a position jump with the same ID. Both still stop. No rebasing, dropping, retrying or resuming. The generator retains its own strict assertion. Offline regression exercises both classifications, both missing-plane errors and unchanged position after rejection. The live captures precede this diagnostic split. No further signal exercise was used to claim a fix.

## 2. B local /256 can be explained by several latched stops

[Original aggregate](M3-D5/b/local-256.jsonl) · [Offline calculation](../../tests/d5/reconstruct.py) · [Output](D5-investigation/reconstruction.log)

The source recorded 11,265 blocks without gaps. The receiver recorded 11,261 blocks, four gaps and the first bad frame at 31,172,077,688. All started at 31,171,374,200. Rack 2 (channel 0) recorded zero faults. Other racks each reported 1–5 gaps. Subtracting failed callbacks from total callbacks gives three distinct lengths of presumed healthy processing.

| Racks | Zero-based channels | Healthy callbacks | First silent frame under the model |
| --- | --- | ---: | ---: |
| 8 | 9, 10 | 2,747 | 31,172,077,688 |
| 3, 5, 9 | 1, 3, 4, 11, 12 | 3,122 | 31,172,173,688 |
| 4, 6, 7, 10 | 2, 5, 6, 7, 8, 13, 14 | 3,134 | 31,172,176,760 |

The [B adapter](../../tests/m3/host.c#L139) fails a rack block on a position jump. The [bridge](../../tests/m3/bridge.rs#L106) signals missing input, triggering [latched silence](../../src/dsp/render.rs#L198). Thousands of later faulted callbacks need no further initiating event. Later gaps may occur in already stopped racks.

**Conditional reconstruction.** Assume one skipped quantum immediately before each group's first fault, the same three receiver omissions (indices 2,747, 3,122 and 3,134), and a fourth isolated receiver omission later within the source interval. These positions are inferred. The first bad frame anchors the first group. Enumerating the fourth omission gives **1,157 exact fits**. One example omits block 3,138. The model scores 29,345,536 silent channel samples. Subtracting 28,654 naturally zero expectations gives **29,316,882 errors** and the impulse gives peak error 0.5.

Of those errors **28,651** had a zero expectation 256 frames earlier. That exactly accounts for every previous-block match. A pure previous-quantum replay would match the previous expectation on every mismatch. The counter tests equality only on mismatches and does not distinguish replayed nonzero data from silence. No genuine replay is required. Isolated replay cannot be excluded without the planes.

[Earlier C4](M3-C4-local-256.md) also fits silence exactly, but had one receiver gap, six simultaneously affected stereo racks and unaffected mono racks. Here two mono racks also failed. The counters do not establish the initiating fault type, gap direction, exact missing positions, clock changes or scheduling cause. The source and receiver measurement windows can end on different callbacks. The reconstruction models receiver totals, not a unique execution schedule. No B rerun could recover those historical data. No common cause with C4, Voice or #5667 is assumed.

## 3. The coordinator could lose the evidence needed for replacement

[Original pause](M3-D5/policy.log) · [Ordinary traced transitions](D5-investigation/policy.log) · [Forced reproduction](D5-investigation/pre.log) · [Corrected result](D5-investigation/hold.log)

The expected addition was Shoal's own reconciliation action. The original audit saw a removal alone. The service had paused before submitting the replacement. Five unforced traced policy transitions succeeded before the fix. The discriminating test held only the muted coordinator, with zero workers, while the observer continued publishing during WirePlumber startup.

| Private server generation 2 | Observed event |
| --- | --- |
| Revision 3 | Coordinator bound Games monitor → Recorder playback |
| 4 | Original link still satisfied |
| 5 | Old endpoint token retired, old link absent, new pair ready |
| 6 | New pair ready. With the old single-slot handoff the service took 6 after 3, lost 4 and 5 and persisted a review pause |
| 7 after correction | Latest graph revalidated, one replacement observed on port 30 in place of 27 |

The [service feed](../../src/feed.rs) now retains up to four displaced immutable views alongside the latest. The GUI remains latest-only. The [coordinator](../../src/service/manager.rs) checks consecutive revisions in the same generation, complete live graphs and exact binding tokens. While both endpoints exist it requires the original satisfied pair and link. After retirement it requires the old link gone, no matching wire and a waiting or ready route. Only the latest view can trigger an edit, through existing planning and ownership checks. The change addresses lost **published** observations. It cannot reconstruct events between publications. The historical log lacks revision detail, so its exact skipped sequence remains unknown.

- [Held policy transition](D5-investigation/hold.log) now records one removal and one addition. Before correction the same intervention produced the original pause.
- [Deliberate removal before retirement](D5-investigation/loss.log) retained a snapshot with both endpoints present and the link absent. Durable pause, zero new submissions.
- [History overflow](D5-investigation/overflow.log) retained a durable pause and zero new submissions. Incomplete or otherwise unverifiable history still requires review.
- [Original C4 gap, five replacement cycles and policy divergence](D5-investigation/c4.log) passed, including 25 changes without repair over 30 seconds and pause preservation across restart.

## Verification and remaining decision

From the repository root, both evidence checks run without a server.

```sh
python -B tests/d5/check_clocks.py
python -B tests/d5/reconstruct.py
```

The [trace](../../src/service/worker/trace.h) is compile-time opt-in for the private worker and test probe. Each process reserves 256 records of 72 bytes before connecting its filter. The callback writes clock data, monotonic entry time, plane masks and status. [Clock harness](../../tests/d5/clock.py) JSON includes link command start/end timestamps, node mappings, server audit and load. Command intervals bracket the observed handoff, without assigning an exact server-internal timestamp to each graph event.

[All-feature tests](D5-investigation/rust.log) passed 61, with both opt-in audits run separately [normally](D5-investigation/pcm.log) and [with trace support compiled](D5-investigation/pcm-trace.log). Each build matched 258,048 samples at each quantum with zero maximum error through 100 edits and passed the Rust allocation audits. Formatting, strict all-feature Clippy and GUI, service and private diagnostic feature checks passed.

The [M2 service suite](D5-investigation/m2.log) passed with and without private policy, including 30-second stalled subscribers. Its policy harness counted six warnings. The retained output has no warning text. The [focused policy regression](../../tests/d5/policy.py) uses the usual QA build and `scripts/build-muted-worker --qa`. Run `python -Bu tests/d5/policy.py` with each of `hold`, `loss` and `overflow` separately. The QA barrier requires an explicitly traced muted fixture with no workers and never participates in signal processing.

**Decision for review.** Retain quarantine on the driver change. A future transition contract would need independent proof of sample correspondence across both clocks, processing history and uninterrupted sibling routes. A change of clock ID alone cannot authorise a timeline reset. For a future B capture, record the first per-rack clock mismatch and first nonzero stale match with bounded per-edge history. No live B replay, upstream polling, timing workaround, hardware or production access was undertaken. Ordinary activation remains safety-muted. All [outstanding live gates](../milestones/M3-D5.md#final-live-verdict-remains-held) stand, including #5667, transient churn, termination and the earlier C4 discontinuity.
