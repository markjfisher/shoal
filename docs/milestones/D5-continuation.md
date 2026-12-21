# D5 continuation after the virtual microphone investigation

**Approved for independent private diagnostics. Final live acceptance remains failed.** The [accepted investigation](../reports/D5-sinks.md) separates monitor signal age from partial restart. Neither question prevents testing the supervised renderer and service on independent native paths. The [approved D5 scope](M3-D5.md), [original exit tests](M3-D.md#d5--held-live-integration-and-final-acceptance), [B–D criteria and stop rules](M3.md#delivery-and-acceptance) and [revised worker contract](D5-native-contract.md) remain in force.

**Submitted by owner** · [Driver-dependent monitor latency #5672](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5672) · [Quantum partial restart #5673](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5673). See [owner-relayed replies and prospective implications](../reports/D5-targets.md) and the [approved synchronous containment contract](D5-synchronous.md).

## Recommended next delivery

Start with **15-channel direct native controls and supervised equivalents**, then exercise control, recovery and GUI lifetime on paths whose controls qualify. One integrated report, with separate verdicts per condition. Non-silent processing is restricted to explicitly verified isolated private diagnostic fixtures.

Use fresh verified hardware-free servers, isolated roots and policy, explicit diagnostic grants and ordinary safety mute. At 48 kHz /1,024 and /256 start the additional steady-state fixtures at the requested quantum. Retain the runtime request and verify negotiation. Let PipeWire assign drivers. Use native filter receivers directly on rack outputs and a transparent source witness. Include a two-receiver fan-out with no virtual monitor. These tests establish direct delivery only.

For each condition record a native generator-to-receiver baseline and, where processing topology matters, an equivalent native filter chain with matching port counts, link order, driver roles, load and lifecycle. Compare the supervised path with the same source and independent analytic or plugin reference. Verify actual assignments. Score both paths separately from their first eligible samples. Never subtract a control's errors, shift PCM, restart identity on a clock change or infer receipt from meters. A failing control fails its own exercise and blocks the corresponding comparison. Ambiguous coverage blocks a pass.

| Work that can proceed independently | Evidence required |
|---|---|
| Offline, muted and policy regressions | Retain M0–M2, A and C coverage. Repeat fault-latch, allocation, compatible-history, stale feedback and mask tests. Exercise missing plugins, invalid output, feedback rejection, permissions, cleanup and durable pauses. Retain the [WirePlumber correction](../reports/D5-investigation.md) and track unavailable App0 coverage separately. |
| Native transport and renderer | Three mono and six stereo channels for ≥60 s per required quantum. Test mono, stereo and asymmetric declarations, non-adjacent mappings, sums, nested LADSPA/LV2 and real state recall. Compare direct, in-process and child paths with 100 spaced impulses per path across single, serial and parallel racks. Require zero extra algorithmic samples, no unexplained delay and zero matched skew. Report measured, declared and plugin delay separately. |
| Live controls and pressure | Two clients, 100 edits including stale revisions and unsaved layout, generation-local applied indices, 5 ms ramps, bypass, mute and independent meter windows. Stall a consumer for 30 s. Require bounded queues, current meters within 1 s and convergence within 5 s of healthy reconnect, with editing disabled. |
| Isolation and explicit recovery | Match clean shared-driver controls. Exercise five kills and five stalls, idle and busy, plus callback-only stalls and plugin faults. Detect active stalls within 2 s, quarantine and reap within 5 s. Require silence or disappearance, no dry leak or replay, explicit recovery and only eligible restoration. Unrelated audio and link identities must remain intact. |
| GUI and endurance after clean prerequisites | ≥60 s GUI churn per quantum while mixing at non-unity gain, at least three each of close, SIGKILL and fresh attachment. Separate ≥10 min nominal 15-channel soak. Preserve zero missing, duplicated, stale, incorrect or misrouted samples, extra xruns and deadline misses. Retain Wayland evidence and 5/5 uncoached Hyprland tasks on eligible paths. |

Record expected and received counts, callback p50/p95/p99/max and deadline headroom, CPU/RSS per process and total, queue peaks, serials, driver cycles and per-node xruns. Bound traces and retain first-failure history with full-run accounting. A signal failure stops that exercise. Unrelated disruption, exposure, ownership breach or data loss stops all work for review.

## What remains open

- **Monitor forwarding.** Keep cold and hot delivery to both real fixture microphone monitors, including role changes, as separate failed requirements. Direct fan-out cannot close them. An upstream explanation of inherent latency would require owner review before any change to the expected contract.
- **Reconfiguration.** Preserve the original 1,024 → forced 256 case alongside the matched-start control. Keep uninterrupted delivery distinct from recovery. Independently exercise shuffled link, idle and wake cycles, policy, rate and quantum changes where feasible. A refused second rate can demonstrate containment only. Unsupported negotiation stays blocked. Retain exploratory /128 and /64 where supported.
- **Historical failures.** Preserve the [original D5 and interrupted B results](../reports/M3-D5.md), [Voice transitions and /256 reconstruction](../reports/D5-investigation.md), [native fan-out failures](../reports/D5-native.md) and all sink captures, including the invalid supplementary worker signal. Keep #5667, 3,584 churn errors, 512 termination errors and both unexplained initiators preceding 20,000,678 and 29,316,882 errors separate. No causal transfer, workaround search, polling or clean-rerun waiver.
- **Sign-off.** Full unchanged B and service equivalents, interrupted C4 cases, policy coverage, owner disposition of prior failures and explicit usability approval remain mandatory. Any repeat of a failed exercise needs a discriminating reason and authority. No compensation, forced driver, production change or hardware trial.

[Independent delivery report](../reports/D5-steady.md) · Failed shared deadline gate. Campaign stopped for owner review.

[First-cycle investigation and C4 correction](../reports/D5-activation.md) · [Approved prospective synchronous fault contract](D5-synchronous.md). Original gate remains failed.
