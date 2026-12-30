# Shoal roadmap and backlog

[Delivered](delivered/README.md) · [Charter](../PROJECT.md#3-product-requirements) · [Public qualification and PipeWire issues](qualification.md)

## Current priority · Native patch synchronisation

[Phase 1](design/native-patch-phase1.md) accepted at `0efcd680`. [Phase 2](design/native-patch-phase2.md) accepted after desktop testing. Review the [Pigments compatibility findings](design/pigments-parameters.md) before Phase 3. Supervised VST3 live editing is opt-in and pending changes are volatile. [Phase 3 recovery](design/native-patch-sync.md#phased-acceptance) remains deferred. Keep the [capacity investigation](#high-priority--session-and-ipc-capacity-investigation) separate.

### Plugin compatibility follow-ups

- **Pigments** — [Native state and discrete parameters](design/pigments-parameters.md) investigated. Review how to preserve verified native observations separately from explicit edits. Keep current validation pending approval.
- **Surge XT** — Investigate patches exceeding the 384 KiB component stream limit, independently of aggregate session and IPC sizing. Establish safe bounds and restore behaviour before considering changes.

See the [capture trials](design/native-patch-phase1.md#capture-reliability).

## Agreed order

| Priority | Work | Charter |
| --- | --- | --- |
| Next | Plugin test laboratory for isolated audition and measurement outside the live studio. Proposed first use case is [individual plugin latency measurement](#individual-plugin-latency-measurement). | R05, R10, R12 |
| 2 | Asynchronous and buffered processing with explicit latency, underrun and recovery behaviour. Retain synchronous execution. | R04, R08, R10, R12 |
| 3 | External automation, OSC and MIDI surfaces with stable addresses, permissions, validation and applied-state feedback. | R14 |

### Individual plugin latency measurement

Build on [delivery 008 · Rack compensation and path measurement](delivered/008-latency.md) so users can determine an override when a plugin’s report is missing or unreliable.

- Show **Latency unknown** beside **Measure plugin latency** in the processor inspector. Explain why the value is missing or unreliable and which joins this affects. For example, Mono Amplifier exposes gain and audio ports but reports no latency. Users should never have to infer zero from a plugin’s name.
- Offer a graph-wide review of processors in use, including nested racks. Group unknown, unreliable and stale results by rack, highlight affected joins and let users open each processor directly. Reviewing existing information sends no test signals.
- On request, run suitable test signals through an isolated copy with the current settings and sample rate, leaving live processing uninterrupted.
- Compare the measured delay with the plugin’s report. Show confidence and limitations. Inconclusive results stay **Unknown** and must never be treated as zero.
- Let the user explicitly apply a reliable measurement as a latency override. Flag measurements that may need repeating after parameter, preset or sample-rate changes.

## High priority · Session and IPC capacity investigation

Investigate capacity **before redesigning persistence**. The [measured Pigments instance](design/parameters.md#measurements) occupies 1,142,281 bytes. Two exceed the current 2 MiB aggregate modern-plugin limit. Multiple saved presets on one instance may also exhaust it. [Everyday controls](delivered/012-parameters.md) change presentation only.

- Size realistic multi-instrument sessions with repeated and distinct builds, Pigments and Surge XT, effects, patches and growing preset banks. Measure session accounting, backups, exports, discovery, service snapshots, editor and worker IPC separately. Identify which limit fails first and what the user sees. Include the [Surge XT component stream rejection](design/native-patch-phase1.md#capture-reliability) at the separate 384 KiB per-stream limit.
- Quantify descriptor deduplication with exact build identity, binary state encoding versus hex, and byte equality of component and controller streams across patches and versions. Include unequal and absent streams. Preserve independent restore semantics and integrity checks.
- Recommend bounded budgets, compatible migration and recovery checks for review. Keep this investigation separate from changing the format or raising limits.

## Alongside daily use

- Track native editor compatibility, vendor presets, larger states and changed-build recovery.

- Investigate pointer and meter redraw costs under hardware acceleration. Check focus, scaling, clipboard, file dialogs and peripheral positions during ordinary use.
- Refine routing and rack workflows where confusing labels, missing glyphs, alignment or repeated steps cause friction. Track plugin compatibility and device return as encountered.
- Confirm transcription of both speakers and exclusion of unrelated playback when convenient.

## Ideas and deferred work

- [Parameter follow-ups](design/parameters.md) include native editor learning, reusable control layout templates, value feedback and separately reviewed transport and persistence work.

- Extend [instrument racks](delivered/011-instruments.md) with independent event wiring, plugin MIDI output, and additional event protocols.
- [Musical timing, transport and external synchronisation](design/musical-timing.md). Investigate a shared standalone clock for hosted instruments and effects, optional external sync and a separate NSM client study. Stopping transport must keep live audio and MIDI flowing.

- **Native Arch Linux packaging and eventual AUR distribution.** Maintain a Shoal `PKGBUILD` declaring `ladspa-host`, `lv2-host`, `vst3-host` and `clap-host` in `provides`. Verify that pacman and yay recognise installed Shoal as satisfying these virtual dependencies without pulling in Reaper or Qtractor. Use `surge-xt-clap` as a dependency-resolution example and check instrument compatibility separately.
  - Integrate with the existing systemd user service, XDG paths and stop–upgrade–start workflow. Preserve sessions, settings and login startup preferences across upgrades.
  - Retain the studio kit for development and non-Arch distributions.
- Embedded editors after floating editors, optional Carla project import and VST2 if demand and licensing justify it.
- Stronger isolation, dry-run restoration and AES70/OCP evaluation where useful.

Add new ideas here until prioritised. Keep detailed proposals in [design](design/). On delivery, move the outcome and evidence to the [numbered log](delivered/README.md) and remove the item from this page.
