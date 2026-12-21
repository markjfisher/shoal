# D5 · First-cycle delivery and residual cleanup

See the [follow-up on the original topologies](D5-targets.md) and [approved prospective contract](../milestones/D5-synchronous.md).

21 December 2026 · [Proposed synchronous contract](../milestones/D5-synchronous.md) · [Original scores and failures](D5-steady.md)

**D5 remains failed.** A private PipeWire 1.6.12 reproduction exposes a window in which a receiver already owes work but its producer cannot yet trigger it. The original low-fan-out cases lack the internal records needed to establish the same cause. C4's stale cleanup rejection was reproduced and corrected in the fixture. No product or service behavior changed.

## /256 evidence

The [original archive](D5-steady/evidence.tar.xz) shows two failures at 48 kHz with the server already configured for 256 frames. The main receiver link became ACTIVE 1.563 µs before the driver's start notification in the edit case and 1.723 µs before it in the asymmetric child case. Each receiver owed source block 1 and began at block 2. The direct witness remained aligned. In the edit case the rack processed block 1 before editing began. The unshifted failures remain 1,723,861 and 289,275 incorrect samples. The 15-channel child control instead missed a completion at ordinal 14 with correct PCM. It is a separate deadline failure.

The [driver start notification](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L2130-L2217) comes after dependency setup. In those two first-cycle cases the callback clock timestamp preceded the start notification by 6.496 and 14.565 µs. The reported ACTIVE event therefore fell between those timestamps. Neither the clock timestamp nor ACTIVE proves when the producer's target became usable. No change to the eligibility oracle follows.

### New worker-free reduction

The [probe](../../tests/d5/steady/activation.py) runs one native mono generator and a sequence of native mono receivers on fresh, matched-start M0 servers with no Shoal DSP, manager, racks, GUI, plugins or virtual monitors in the path. It uses the existing private [instrumented build](../../tests/m3/internal/instrument.py), automatic driver assignment and native synchronous filters. Each link command waits for server acknowledgement. Capture includes startup through eight full cycles after the last attachment, with no PCM alignment search. Stop adding receivers on observing an incomplete cycle. Stop each series on its first failure. A second series added producer instrumentation to identify the missing dependency. The final comparison reduced fan-out to four.

| Series | Result |
|---|---|
| [Server trace](D5-activation/activation-0.json.gz) | First fixture failed. 20 links established. rx15 and rx16 owed block 8 and began at 9. One incomplete cycle, 5,120 wrong of 70,912 checked samples including source. |
| [Server and producer](D5-activation/activation-producer-0.json.gz) | First fixture failed. 19 links established. Three incomplete cycles, 9,216 wrong of 65,280 checked samples including source. Existing receivers stayed aligned. |
| [Four-receiver comparison](D5-activation/) | 12/12 fresh fixtures passed, all 48 starts aligned. No estimate of population failure frequency or minimum failing width follows. |

### First observable difference

All times below are relative to each receiver's first eligible driver start. Source ordinal zero is the generator's first block. Negative activation means the producer had installed its target before the required cycle.

| Receiver | Owed → first received | Producer target active (ms) | First eligible producer trigger attempt (ms) |
|---|---|---:|---:|
| rx14 | 7 → 7 | −4.631 | 0.024 |
| rx15 | 7 → 10 | +12.568 | 16.039 |
| rx16 | 8 → 10 | +7.256 | 10.707 |
| rx17 | 8 → 10 | +7.272 | 10.709 |
| rx18 | 9 → 10 | +1.943 | 5.368 |

In cycle 7, the server had counted two dependencies for both rx14 and rx15. Driver 14 attempted both triggers. Producer 199 processed the block and triggered rx14. Its local target list still lacked rx15, even though link 218 had become ACTIVE 1.712 ms before the cycle. At the next reset rx14 had zero pending and rx15 still had one. The latter repeated until cycle 10. The producer installed the four missing targets in a group about 12.57–12.62 ms after cycle 7 started. All four first ran in cycle 10. This is missed initial delivery. The incorrect-sample totals include subsequent ordinal displacement and do not imply sustained consumption of an old buffer.

The [server creates a peer](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L1644-L1650) and [sends activation information](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-client-node/client-node.c#L1278-L1301). [The remote client installs a local target](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-client-node/remote-node.c#L803-L856). [Server link activation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L818-L834) follows port I/O setup. The [target accounting code](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L137-L153) distinguishes server dependencies from exported client targets. This distribution explains how the two views could differ.

**Limits.** The new trace localizes the missing producer contribution. It does not locate the delay within protocol dispatch, client control scheduling or data-loop installation. Both large runs first affected the sixteenth receiver. That is an observation, not a demonstrated capacity limit. The smaller tests did not reproduce the original narrow timing window conclusively. No upstream contract violation or common cause with #5667, #5672 or #5673 has been established. No startup sleep, discarded prefix, forced driver, latency allowance or workaround is proposed.

To inspect the evidence without a server, run `python -B tests/d5/steady/explain.py` from the repository root. It checks the archived event and ordinal relationships, including the pending dependency at each missed reset. Files contain timing records, first errors and aggregate unshifted scores, not complete PCM.

## C4 residual cleanup

The original case removed an externally cleared residual after a deliberately failed stereo compensation. The failed result and both durable pauses were already verified. [First reproduction](D5-activation/case0.json.gz) and [instrumented reproduction](D5-activation/case1.json.gz) both show the same server generation 1 and session revision 2, but observation 7 → 8 and service sequence 11 → 12 between preview and release. The [temporary QA feed trace](D5-activation/feed.log) shows Stereo node 144 changing from running to idle in observation 8, after the link disappeared. The original rejection has the same initial token suffix, but no corresponding post-rejection snapshot. The [service](../../src/service/manager.rs#L1214-L1229) correctly refused a stale authorization.

The [test correction](../../tests/m3/c4.py#L568-L641) observes the same bound worker's idle state through the existing canvas subscription. It checks the instance, node token, session revision, links, routes and pending state. It explicitly challenges the stale release, checks the manager is alive and the audit unchanged, then requires a matching fresh rack preview before release. No automatic retry, delay or product guard change. A [development check](D5-activation/no-preview.log) confirmed that a canvas token alone does not authorize release.

[Three focused cases](D5-activation/residual.log) and the [full default C4 suite](D5-activation/full.log) passed. A [final focused case](D5-activation/stale.log) also checked the exact stale reason using the removal observation when distinct (8 → 9). The full suite preceded that final test assertion refinement. All C4 workers stayed in the private muted fixture. The historical failure remains recorded.

## Path to completion

1. Review the prospective synchronous contract. Keep the original failed verdict, including 34 incomplete cycles, affected receiver gap and the stopped campaign. No fault campaign was resumed here.
2. If authorized, instrument both ends of the original small topology, recording activation dispatch, target installation, driver reset and callback eligibility together. Compare against the new witness before assigning cause. Resolve the separate 15-channel deadline miss before its supervised comparison. No clean run can waive either.
3. Retain the [continuation gates](../milestones/D5-continuation.md), including the existing upstream dependencies, all historical initiators and unexplained signal failures, first-cycle and normal-operation deadlines, interrupted fault/recovery tests, managed restoration, full live comparisons, sustained soak and owner tasks. No production, hardware or M8 progression. No issue polling.
