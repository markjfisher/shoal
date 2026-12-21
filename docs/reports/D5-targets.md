# D5 · Target registration and synchronous acceptance

21 December 2026 · [Approved prospective fault contract](../milestones/D5-synchronous.md) · [Earlier reduction](D5-activation.md) · [Original matrix](D5-steady.md)

**Live acceptance remains failed.** Producer target registration demonstrably cost an existing receiver a block and the driver a completion in a new 15-channel control. It does **not** establish the cause of either historical first-block loss or the historical deadline-only miss. Testing stopped at the new failure. No production code or C4 changes.

## Owner-relayed upstream feedback

- [#5672, Wim Taymans](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5672#note_3871123) · [Exact reply](../upstream/driver-monitor-latency.md). The maintainer agrees the observed driving-monitor behaviour is expected. This supports treating one cycle of signal age in this topology as inherent. Adding that cycle to latency reporting is tentative. The [measured declarations](D5-sinks.md) were zero. No established reporting fix, reliable role-change indication or universal one-cycle guarantee follows.
- [#5673, Wim Taymans](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5673#note_3871134) · [Exact reply](../upstream/quantum-partial-restart.md). Partial restart is **probably** permitted and clients **probably cannot** reliably detect the loss. Both statements are tentative. Surviving serials, no clock warning and successful recovery cannot certify delivery. This concerns quantum reconfiguration, not the fixed-quantum experiment below.

**Proposed scoring for review only.** Retain unshifted PCM and zero additional Shoal transport latency on every direct path. Separately report native monitor age against an independently established driver role and matched native control. In stable segments predict current identity for the follower and preceding identity for the driver (5.333 ms at /256 or 21.333 ms at /1,024). Independently score declaration accuracy and coverage. Never fit an offset to samples, credit an initial zero as delivered audio, discard transition blocks or infer a role from lag. Uncertain boundaries block a pass. A role-aware expectation would require explicit owner approval and would not resolve undeclared latency.

For reconfiguration retain the uninterrupted-delivery gate including surviving branches. Score independent source-to-receiver identity, what the client actually observed, safe processing and recovery separately. A missing block still fails continuity even if permitted upstream. Require correct handling of available indications and use external evidence for loss detection. Universal client detection remains unproven. Neither reply changes existing scores, excuses a normal deadline miss or resolves #5667.

## Fixed 48 kHz /256 investigation

Fresh verified hardware-free M0 servers, matching initial quantum, automatic driver assignment, original matrix attachment order, witness, mirror and independent unshifted scorer. Only the supervised mono case used the explicit private worker grant. Child controls use the B host and renderer without the service. Ordinary activation stays safety-muted. No load injection, scheduling changes or timing adjustments.

The [startup probe](../../tests/d5/steady/targets.py) observes attachment through 38 requested full cycles after the last activation. It does not repeat the edit, soak or complete duration tests. [Private 1.6.12 build](../../tests/d5/steady/edge_build.sh) from the pinned local archive, with [bounded journals](../../tests/d5/steady/edge_probes.py) on server and clients. Instrumentation can change race frequency. These counts describe this sample only.

| Original topology | New observations | Closest first line ACTIVE before start | Minimum producer installation lead over that ACTIVE |
|---|---|---:|---:|
| Supervised mono before edits | 16/16 startup passes | 115.626 µs | 228.677 µs |
| Asymmetric 3→2 child | 16/16 startup passes | 61.215 µs | 230.430 µs |
| 15 channels, nine children | Two passes, one blocked, one failed | 147.244 µs | 248.784 µs |

**Low fan-out unresolved.** The original leads were only 1.563 and 1.723 µs, both inside the interval between the callback clock timestamp and driver start notification. Both original drivers reported incomplete on cycle 1 (+5,332.044 and +5,333.117 µs respectively) and line began on cycle 2. That is compatible with a counted but unsatisfied dependency, without identifying the outstanding participant. All 32 new producers installed the first line target before ACTIVE and triggered it in the owed cycle. The original traces lack the reset, client installation and eligibility records to distinguish late producer installation from a receiver still becoming ready or a missing return trigger. Neither the historical 1,723,861 nor 289,275 wrong samples are cleared.

**Wide control failed.** [00](D5-targets/wide-00.json.gz) was blocked on mid-cycle activation of link 252 with correct samples. It remains blocked. [01](D5-targets/wide-01.json.gz) and [02](D5-targets/wide-02.json.gz) passed. [03](D5-targets/wide-03.json.gz) failed during attachment of lane 3 (zero-based). No further trials. The following times are relative to start 6 on driver 14, in µs.

| Time | Event |
|---:|---|
| −34.404 / −34.043 | Server activates target 140→210 and begins preparing the peer notification. |
| −0.741 | Driver sees **five** required at receiver 210 before reset. Link 242 is not ACTIVE yet. |
| +1.593 to +42.600 | Driver and existing producers 128, 136 and 132 reduce pending from five to one. |
| +28.964 / +46.998 | Producer 140 wakes. Its client enters peer handling later. |
| +49.533 / +67.646 | Producer signals the driver without attempting 210. Only afterwards is 210 installed locally. |
| +347.1 | Link 242 becomes ACTIVE. Lane 3 owes audio from cycle 7. Existing lanes already owe cycle 6. |
| +5,333.568 / +5,334.2 | Receiver alone still owes work, pending one, untriggered. Driver reports incomplete. |
| +5,372.480 | In cycle 7 producer 140 finally signals 210, pending reaches zero and the receiver wakes. |

This is the [high-fan-out mechanism](D5-activation.md) on a growing fan-in, here affecting **existing** channels before the new edge owes samples. The missing contribution is in native dependency dispatch. No Shoal DSP change is indicated. This control includes Shoal code, unlike the earlier worker-free reduction. The server's link notification is not the dependency installation point.

Line delivered cycles 2–5, missed 6 and flagged failure on 7. The capture stopped advancing after four valid blocks. The scorer retained **132,590 wrong of 134,400** comparisons including unfilled capture space, not that many observed corrupted samples. Mixer out-of-buffer warnings were also seen. The initiating missed wake is independently observable. The witness and mirror matched 138,752 and 11,776 samples respectively within the shortened window. Duration and receiver coverage failed to qualify. No injected fault exception applies.

## Why the old 15-channel miss remains separate

In the [original archive](D5-steady/evidence.tar.xz), relative to start 14, generator→rack link 259 became ACTIVE at −39.283 µs. Generator, witness, mirror and line all ran. Line entered at +42.249 µs and recorded 0.701 µs of processing. Rack→line link 260 was only registered at +2,402.264 µs. Link 261 at +5,129.556 µs reused the existing generator/witness peer. The driver reported incomplete at +5,342.013 µs. That cannot be the new incident's missed line wake.

A missed first render on rack 6 is also unlikely. Lane 9 first owed output at block 15. Its [240-sample startup ramp](../../src/dsp/render.rs) would predict −0.00001681646 on its first sample if rendering began there. The [oracle](../../tests/d5/steady/verify.c) expected −0.00403594971 after the block 14 render. All 43,241,728 line comparisons passed within 1e−5. This constrains DSP progress, without proving timely driver acknowledgement. Native child counters start after attachment. No historical per-target pending snapshot identifies the outstanding obligation. The deadline failure stands.

## Recheck without audio

Run `python tests/d5/steady/target_history.py` and `python tests/d5/steady/explain.py` from the repository. Both passed offline. The [36 captures](D5-targets/) contain scorecard, server events, callback records and process journals, without raw PCM. Journal tuples contain monotonic ns, tag and six fields. Tags 20/21/22 mark target activation, pre-reset and wake. 23/24 bracket trigger attempts, 25 snapshots obligations before recovery, 30 marks server peer preparation and 31–33 client receipt and addition. No journal saturated. Offline checks verify recorded timing and scores, not an independent rescore from PCM.

## Recommended order after review

**Subsequent owner direction.** Preserve the full gates below for public acceptance. Prioritise the [bounded owner preview](../milestones/owner-preview.md). The [submission draft](../upstream/target-registration.md) and [attachment](../upstream/target-registration.tar.gz) are prepared, not submitted. Defer further scheduling investigations unless a concrete preview blocker requires one.

1. **Native dependency ordering.** Offer the new pre-ACTIVE evidence and earlier worker-free trace for upstream review separately from #5667, #5672 and #5673. Ask how a synchronous dependency is guaranteed triggerable on its first counted cycle. Seek a supported guarantee or a specific correction before repeating the failed wide control. Keep supervised /256 blocked.
2. **Unresolved starts and deadline.** On an authorized discriminating repeat capture driver eligibility immediately after reset, active driver and inactive skips, client return-to-driver installation and final pending owner alongside the existing traces. Require the original narrow activation window or a matching failure before attributing cause. No timing sweeps or grace cycles.
3. **Shoal and containment.** No new Shoal defect established. Retain the [C4 fixture correction](D5-activation.md), stale refusal and ownership checks. After clean matched controls, complete the interrupted fault series under the approved four verdicts of process isolation, unrelated signal continuity, shared scheduling isolation and controlled recovery. The historical 34 missed completions remain failed.
4. **Final acceptance.** Complete the [remaining matrix](../milestones/D5-continuation.md), including full durations, supervised impulse, edit and GUI tests, managed restoration, policy, reconfiguration, soak and owner tasks. Require explicit disposition of all historical failures including churn, termination, clock gaps and stale delivery. Hold M8, production and hardware. No issue polling or submission.
