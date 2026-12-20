# M3 Slice D · Attached rack controls and live acceptance

**Approved · 20 December 2026 · [D1 evidence](../reports/M3-D1.md) accepted after Hyprland review · [D2 evidence](../reports/M3-D2.md) functionally accepted**

R04, R08–10, R13 with R01–03 and R12 safeguards. [Original D criteria](M3.md#d--attached-controls-and-continuous-processing--r04-r0810-r13), [signal and parameter contracts](M3.md#signal-contract) and [live gates](M3-C.md#live-acceptance-held-separately) remain binding. This plan changes delivery order and separates the evidence. Stop for owner review after each checkpoint.

## Delivery sequence

Deliver the rack inspector, editing and managed patching against genuine private workers with enforced silence. Prove the control path separately using deterministic offline rendering. Hold native non-silent application and continuity for a separate decision. **D1 and D2 complete. [D3 workspace plan](M3-D3.md) approved. [D3a rack workspace](../reports/M3-D3a.md) accepted. [D3b parameter inspector](../reports/M3-D3b.md) accepted. [D3c output maps](../reports/M3-D3c.md) and [D4 offline diagnostics](../reports/M3-D4.md) functionally accepted on automated evidence. M3 live acceptance and D5 remain open. [Offline M4 proposal](M4.md) awaiting review.** No dependency on upstream feedback for D1–D4.

| Checkpoint | Evidence sufficient for this checkpoint | Still unproven |
| --- | --- | --- |
| D1 · Observe | Attached windows agree with the manager and independent registry | Editing or audio |
| D2 · Configure and patch | Durable definitions, real private nodes and owned links survive client churn | Processing or sample continuity |
| D3 · Control | GUI and CLI use the same validated commands, durable targets and recovery rules | Application to live samples |
| D4 · Meter and diagnose | Known offline samples, renderer acknowledgements, GUI presentation and bounded backpressure | Fresh delivery through PipeWire |
| D5 · Live exit, held | Independent sample evidence through the actual service workers and owner sign-off | No waiver by earlier checkpoints |

The [C4 review](../reports/M3-C4-local-256.md) shows why the distinction matters. Callbacks can continue while a latched stop produces silence. A moving heartbeat, a solid cable, an accepted command and correct offline arithmetic each answer a different question.

## Architecture and permissions

- Retain the existing canvas, inspector style, M2 selection and cable gestures, manager as sole writer and one supervised native filter per rack. Use a focused rack panel. Never put a worker, audio callback or second routing authority in a window.
- Preserve standalone read-only, temporary and ordinary M2 service behaviour. Rack management requires the verified private fixture and explicit manager opt-in. Each attached client starts read-only. Require an explicit edit grant for that connection, fresh preview for activation or disruptive operations, current expectations and existing ownership checks. Reconnect invalidates grants, drafts requiring revalidation and in-flight authority. Keep tickets internal. Never blindly retry a client edit.
- C2 provides simulated control operations and C4 provides real muted supervision and routing. Neither alone supplies the combined workflow. Extract shared validation and command handling incrementally. Keep the model, muted worker and offline renderer distinguishable at every boundary. The private native helper must remain incapable of emitting nonzero audio throughout D1–D4. No session field or GUI command may override that restriction.
- Separate observed graph, durable document, client layout draft, transient control lease, manager acceptance, worker generation and proven applied state. Only PipeWire observations draw solid wires. Only feedback from the matching generation and sequence can advance applied state. An unavailable meter is distinct from a measured zero. A safety stop takes precedence over bypass, mute targets and stale telemetry.

## D1 · Inspect and follow real racks

Attach the existing GUI to C4 in view mode. Show rack identity, declared versus verified ports, shape, worker state, safety mute, incident links, route owner, pauses and next safe action. Use friendly labels with full machine names, UUIDs and live tokens available in the inspector. Keep unresolved definitions in the panel without inventing canvas nodes.

**Acceptance**

1. Run two view windows against the standard studio fixture. Compare all three racks and 11 ports with CLI and independent dumps, including both AUX0 ports. Confirm the [C4 walkthrough](../rack-recovery.md) using CLI actions. Both windows show the 16 → 19 → 17 → 18 → 19 link sequence after convergence.
2. Exercise explicit stop, crash, quarantine, restart, missing source, divergence, stale binding and manager replacement. Compare generation and serial changes with surviving identities. Old feedback cannot update a replacement. After healthy reattachment converge within 5 s, with editing disabled.
3. Open, select, inspect, close and kill either window. Require zero GUI-originated mutations, durable writes, new workers or unsolicited restarts. Capture normal, missing, paused, failed and restored states. Do not claim signal continuity.

## D2 · Configure boundaries and manage connections

Bring C2 definition operations to the private manager with C4 live preconditions. Support create, rename, label, inspect, stopped shape replacement and guarded removal. Show the exact diff, dependencies and external disruption before destructive action. Reuse M2 managed gestures with verified rack endpoints.

**Acceptance**

1. From an empty disposable session create muted, unrouted 1×1, 2×2 and 3×2 racks. Exercise 1×2, 2×1 and repeated or absent channel labels. Round-trip save, export, import and reopen. Compare declarations, keys, labels, map order, layout and intent. An imported session has a fresh namespace and stays inactive.
2. Edit display names and port labels while bound. Require unchanged machine keys, live node and port serials, worker PIDs and links. Verify non-adjacent mapping, fan-in, fan-out, deliberate cross-channel routing and optional unambiguous FL/FR pairing. Preserve independent channel deletion. No pairing from label, AUX index or position.
3. Reject live boundary changes, dangling references, linked removal, forged bindings and stale previews with zero side effects. Require reviewed stop, explicit reference resolution and fresh binding for shape replacement. Preserve unchanged UUIDs. No silent removal of foreign links.
4. Run the C4 selective-restoration sequence from the GUI with one editor and one viewer. Repeat five worker-loss and recovery cycles. Exactly one creation per eligible missing pair within 2 s of authorisation and complete availability. Verify no resurrection after deletion, no repair of paused routes, whole-selection refusal for mixed ownership and unaffected sibling identities. Retain the complete C4 policy and recovery tests, including the documented App0 limitation.

## D3 · Edit control targets without enabling audio

Expose a bounded matrix with input gain, signed sends, explicit sums, trim, mute and reviewed dry maps. Use stable rack, processor and parameter keys and typed metadata. Show proposed changes, temporary adjustment, committed target and application status separately. Provide explicit commit and cancel independent of mouse release. Display the actual safety override beside any requested unmute or bypass.

**Acceptance**

1. Use the real service and a disposable document with concurrent editor and viewer. Exercise at least 100 valid changes across GUI and CLI, plus stale, invalid and read-only requests. Include an unsaved layout, competing edits from the same revision and a reconnect. Account for every result. Exactly one competing commit wins. Zero lost commits, unsolicited route changes, overwritten layouts or identity churn.
2. Cancel, disconnect, expire and kill an adjusting client. Require zero writes for transient-only changes. Check revision, backup and reopened targets. Inject failed save, uncertain publication, lost acknowledgement and rejected application with the C2 test facilities. Require accurate pending, failed or unknown status, no unverified replay and durable publication before committed dispatch.
3. Test saturation and safety priority. Confirm the muted helper never reports audible application, ramp completion or synthetic live levels. Check feedback including dry paths, monitors and staged routes at preview and dispatch. Reject unsafe proposals and preserve foreign ownership on later conflicts.

## D4 · Offline application, meter presentation and pressure

Drive the existing A renderer in a clearly marked, test-only offline process with no PipeWire output. Reuse D3 commands and the intended bounded feedback path. Keep synthetic values out of real rack status. This validates UI behaviour using computed samples while preserving the native helper's hard safety boundary.

**Acceptance**

1. Compare individual channels and an explicit sum against an independent reference at 44.1, 48 and 96 kHz with irregular blocks. Retain A's ≤0.00001 normalized error, exact mute and unmapped silence, 5 ms ramps, retargeting and matrix transitions. Verify dry bypass skips trim while output mute and safety silence win. Match accepted, applied and ramp-complete sequences to the actual offline block and sample.
2. Use known silence, signed impulses, unequal tones and over-range samples. Compare peak and RMS against the reference for every complete 100 ms window within 0.00001 normalized error. Check peak hold, latched over-range and non-finite fault indication. Label simulated or offline evidence explicitly.
3. Inject a discontinuity offline. Verify first failure, latched stop, continuing failed-block count and immediate zero output through at least 6,518 callbacks. Show faulted silence distinctly from ordinary mute, disconnected input and missing telemetry. No automatic reset, unmute or dry path. Reject stale pre-recovery feedback.
4. Stall one consumer for 30 s during control changes. Report queue bounds and peaks, coalescing, dropped updates, service and GUI CPU and RSS. Preserve the four MiB frame limit, responsive healthy client, bounded memory and safety priority. Following healthy reattachment require current meters within 1 s and full state within 5 s. No edit grant survives reconnect. Repeat A allocation and reclamation audits.

## D5 · Held live integration and final acceptance

**Requires separate owner authorisation before native non-silent integration or experiments.** Preserve the [B and C signal gates](M3-C.md#live-acceptance-held-separately), including the original churn anomaly, captured publication-order failure, termination-boundary observation and C4 local /256 discontinuity. Keep PipeWire #5667 documented without polling or workaround work. Each outstanding observation needs explicit disposition. No timing heuristic, discarded prefix, compensating delay, shifted oracle or weakened assertion.

- Integrate the A renderer and real applied feedback in the supervised worker only after review. Retain explicit private diagnostic permission, default silence, validated generation, bounded transport, RT ownership and control-thread reclamation. Ordinary live activation stays gated.
- Require the full unchanged B suite, service-path equivalents from the first sample, original isolation stop rule and all [M3 evidence requirements](M3.md#evidence-and-stop-rules). Include blocked cases from the C4 run. Retain exploratory /128 and /64 measurements where supported.
- Repeat the [15-channel exit scenario](M3.md) at 48 kHz /1,024 and /256 with matched clean controls and ≥60 s GUI churn per configuration. Include normal close, SIGKILL and fresh attachment at least three times each while mixing with non-unity gain. Verify independent samples, real applied sequences and meter response. Require unchanged surviving link identities and zero missing, duplicated, stale, wrong or misrouted samples, unexplained delay, dry leaks, extra xruns or missed deadlines. Run the separate ≥10 minute nominal 15-channel soak.
- Keep all five original uncoached Hyprland tasks, including real metered gain/mute/bypass and reconnect during audio. Require 5/5, zero unintended edits and explicit owner sign-off. Earlier muted walkthroughs and offline meter checks cannot satisfy the live tasks.

## Review evidence and boundaries

For each checkpoint deliver local commits, a reproducible walkthrough, negative cases, measurements, failures and explicit pass, fail or blocked status. Capture native Wayland frames at 1920×1080 and the owner's actual resolution and scale, recording logical and physical dimensions. Include mapping, pending changes, metering source, missing endpoints and recovery as available. Compare CLI, disk and independent registry evidence for native cases. Keep all M0–M2, A and C regressions and the live exit requirements. Schedule live tests only with explicit authority. Mark deferred tests unrun. Stop immediately for unrelated audio disruption, unsafe exposure, ownership breach or data loss.

No production graph, unattended activation, plugin hosting, external protocols, general graph editor or unrelated UI backlog work. Rack names and port labels are the requested rack-specific exception. Approval of a checkpoint does not authorise its successor or close M3.
