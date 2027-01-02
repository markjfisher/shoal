# Shoal roadmap and backlog

[Delivered](delivered/README.md) · [Charter](../PROJECT.md#3-product-requirements) · [Public qualification and PipeWire issues](qualification.md)

## Startup · design review

[Display-independent startup and bridge measurements](design/headless.md) · [Bridge qualification and unpublished upstream draft](design/yabridge/README.md) · Review callback overlap and endEdit cost before submission. Retain the four-second workaround, verified restoration and shutdown protection. Immediate core startup, rack-local readiness and late editor availability remain separate follow-ups.

## High priority · Studio capacity

[Approved sequence and measurements](design/studio-capacity.md) · [Original investigation](design/session-capacity.md) · [Surge restoration accepted](design/surge-restore.md)

[Discovery, live structural edits and concurrent editors accepted](delivered/014-discovery.md) · [Stage 2 IPC accepted](delivered/015-studio-ipc.md) · [Stage 3 session capacity awaiting desktop acceptance](delivered/016-session-capacity.md)

- **Desktop review · [Performance monitoring](delivered/017-performance.md)** · ready for desktop review after Stage 3 and before Stage 4. Keep an independent Performance window across navigation, with 15 minutes of in-memory samples, pause and inspection, markers and CSV export. Repeat the isolated overhead comparison on the studio desktop before qualification.
- **Desktop review · [Universal rack ports](delivered/018-universal-racks.md)** · R03, R04, R06, R08–R10, R12. Steps 1 and 2 of the [approved design](design/universal-racks.md) ship together. Progressive startup passed desktop testing. [Direct Mixer editing](delivered/018-universal-racks.md#mixer-follow-up) and matching return names are ready for review. Check Pads, legacy recall, connected child boundaries, live handoff and recovery. Multiple MIDI ports and explicit internal MIDI routing across child boundaries remain a separate future delivery.
- **Desktop review · [Rack master gain and mute](delivered/019-rack-master.md)** · Check Pads with four outputs, unequal trims and individual mutes.
- [Subrack creation and port editing](delivered/020-subrack-ports.md) is ready for desktop review. Check creation, cancellation and editing from both parent and child graphs.
- [Mixer matrix presets](delivered/021-matrix-presets.md) passed desktop acceptance. The expanded graph mixer remains separate.
- **Desktop review · [Rack library](delivered/022-rack-library.md)** · Inspect Blend, insert a copy, then try sharing and recovering a test snapshot. Tags, folders, linked instances, version browsing and offline editing are deferred.

### Stage 4 · Responsiveness and performance

[Stage 4 measurements](design/studio-responsiveness.md) · [Live performance vision](design/live-performance.md) (future direction only)

- **4A · Desktop review** · [Temporary adjustments](delivered/023-temporary-adjustments.md) reuse the validated session. Review sustained movement separately from the final save.
- **4B · After review** · Durable save efficiency and reuse of validation and compilation.
- **4C** · Isolate unrelated controls from persistence, recovery and plugin preparation. Test deliberately slow storage. This remains an architectural objective even if earlier steps meet the latency targets.
- **4D** · GUI revision reconstruction and structural undo memory pressure.
- **4E** · Sustained qualification and hardware acceptance before Stage 5 failure and compatibility checks.
- Retain Zstandard-compressed JSON as a future storage option for its size savings, even without faster saves. Bound decompression and preserve recovery.
- Review live default enablement separately. Retain the capability gate, synchronous fallback and explicit opt-out.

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

## Alongside daily use

- Explain disabled recovery actions in View mode with “Enable Managed Edit to recover or discard”. Show the current live or synchronous verification mode in the Inspector before the first native patch change, including after restart.

- Track native editor compatibility, vendor presets, larger states and changed-build recovery.

- Investigate pointer and meter redraw costs under hardware acceleration. Check focus, scaling, clipboard, file dialogs and peripheral positions during ordinary use.
- Refine routing and rack workflows where confusing labels, missing glyphs, alignment or repeated steps cause friction. Track plugin compatibility and device return as encountered.
- Confirm transcription of both speakers and exclusion of unrelated playback when convenient.

## Ideas and deferred work

- [Distributed studio](design/distributed-studio.md) · Long-term direction only. Explore remote management, network audio and MIDI endpoints, and whole-rack processing agents independently. Keep local operation the default. No change to milestone order.

- **Visualise mixer routing within the rack graph.** Investigate an optional expansion of Mixer Returns so users can trace a signal from an external input through processing, return gain, sends and output mixing to each external output. Show dry bypass paths where active.
  - Keep one-to-one routes compact. Expand custom mixes to show which returns feed each output, with send levels, output trim and mute state.
  - Retain the Mixer tab as an alternative view of the same [rack configuration](design/universal-racks.md). Both views must reflect the same settings without duplicate routing state, additional DSP stages or a separate processing architecture.

- [Parameter follow-ups](design/parameters.md) include native editor learning, reusable control layout templates, value feedback and separately reviewed transport and persistence work.

- Extend [instrument racks](delivered/011-instruments.md) with multiple MIDI inputs and outputs, explicit event routing across subrack boundaries, plugin MIDI output and additional event protocols. Separate from [universal audio ports](design/universal-racks.md).
- [Musical timing, transport and external synchronisation](design/musical-timing.md). Investigate a shared standalone clock for hosted instruments and effects, optional external sync and a separate NSM client study. Stopping transport must keep live audio and MIDI flowing.

- **Native Arch Linux packaging and eventual AUR distribution.** Maintain a Shoal `PKGBUILD` declaring `ladspa-host`, `lv2-host`, `vst3-host` and `clap-host` in `provides`. Verify that pacman and yay recognise installed Shoal as satisfying these virtual dependencies without pulling in Reaper or Qtractor. Use `surge-xt-clap` as a dependency-resolution example and check instrument compatibility separately.
  - Integrate with the existing systemd user service, XDG paths and stop–upgrade–start workflow. Preserve sessions, settings and login startup preferences across upgrades.
  - Retain the studio kit for development and non-Arch distributions.
- Embedded editors after floating editors, optional Carla project import and VST2 if demand and licensing justify it.
- Stronger isolation, dry-run restoration and AES70/OCP evaluation where useful.

Add new ideas here until prioritised. Keep detailed proposals in [design](design/). On delivery, move the outcome and evidence to the [numbered log](delivered/README.md) and remove the item from this page.
