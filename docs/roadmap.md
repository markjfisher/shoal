# Shoal roadmap · 23 December 2026

Shoal is the owner's daily audio environment. This is the agreed order for substantial functional work against the [original charter](../PROJECT.md#3-product-requirements). Only item 1 is authorised for implementation. Review it before starting item 2.

## Functional priorities

| Order | Delivery | Scope and charter |
| --- | --- | --- |
| 1 | [PipeWire restart recovery](#recovery-after-a-pipewire-restart) | Recover the running studio and attached graph automatically, retaining deliberate holds and saved intent. R03, R08, R12 |
| 2 | [Shoal-managed virtual audio devices](#shoal-managed-virtual-audio-devices) | Create playback outputs and virtual microphones in Shoal. Offer optional migration from external definitions. R01–03, R08–10, R12–13 |
| 3 | Floating native plugin editors | Start with supported LV2 editors under Wayland and XWayland. Keep the generic editor, synchronise parameters and state, isolate editor faults and preserve headless operation. R05–08, R12 |
| 4 | More plugin formats | Prioritise VST3 and CLAP. Extend discovery, state, presets, controls, editors and fault handling per format. R05–07, R11–12 |
| 5 | Latency measurement and compensation | Distinguish measured path delay, buffer timing and reported plugin latency. Align parallel paths and re-evaluate after graph or latency changes. R04, R06, R10 |
| 6 | MIDI and instruments | Route MIDI ports and restore routes first. Follow with instrument hosting and MIDI processing, including event timing and channel mapping. R01–06 |
| 7 | Plugin test laboratory | Audition and measure isolated instances outside the live studio. Build on existing scan and offline diagnostics. R05, R10, R12 |
| 8 | Asynchronous and buffered execution | Offer deliberate execution choices for expensive or unreliable processing. Account for added latency, underruns and recovery. Preserve synchronous processing as the baseline. R04, R08, R10, R12 |
| 9 | External automation and surfaces | OSC and MIDI control surfaces with stable typed addresses, permissions, validation and applied-state feedback. Keep network access separate from private IPC and audio threads. R14 |

**Deferred options.** Retain embedded editors where practical after floating editor support, optional Carla project import alongside native JSON, VST2 only with demonstrated need and an acceptable dependency and licensing path, and AES70/OCP evaluation where useful. Continue enhanced isolation, dry-run restore and compatibility improvements against concrete needs.

## Daily use and smaller improvements

- Preserve the [Add and Replace decisions](destination-decisions.md), explicit destination scope, intentional fan-out and user-controlled external disconnection. The owner confirmed WoW returned to Games alone after relaunch and Omaview returned to Desktop alone after seeking. Null may appear briefly on recreation.
- Maintain LADSPA and LV2 discovery, generic controls, presets, state and reusable nested racks. Keep floating-point headroom, overload reporting and worker isolation. Follow up compatibility issues with real plugins.
- Continue [UI and usability refinements](UI-backlog.md), monitoring and fixes from real use alongside the list. The owner confirmed card controls, virtual microphone attenuation, optional peak hold and the Performance panel. Investigate redraw cost during pointer motion and meter activity as opportunities arise. Keep hardware acceleration and ordinary device return under observation.
- Retain GUI-independent startup, optional systemd login, existing XDG documents and the standard [installation workflow](productionizing/owner.md) via `scripts/package-studio` and `target/studio-kit/install`. Preserve the Carla fallback. Two-way Discord and mixed recording have desktop evidence. Confirm real transcription of both speakers and exclusion of unrelated playback when convenient.

## Separate evidence and public qualification

Owner acceptance does not close public D5. Retain the [daily review](reports/installed-daily.md), [interrupted session recovery](reports/transparent-recovery.md), [setup-cycle anomaly](reports/installed-headroom.md), [native continuity results](reports/D5-native.md), [driver-dependent monitor latency and partial restart](reports/D5-sinks.md) and [upstream findings](reports/D5-targets.md). Driver continuity, shared scheduling under worker stalls and comparable hardware measurements remain separate from recovering after server loss. No timed trial, upstream polling or general qualification campaign is scheduled.

## Recovery after a PipeWire restart

**Priority 1 · Candidate ready for owner review.** The service now rechecks the configured endpoint and PipeWire process after loss, even when systemd retains the same listener. It retires the old workers, bindings and permissions, waits for a fresh graph and reconciles saved intent. The canvas stays subscribed during synchronisation. See the [owner guide](productionizing/owner.md#if-pipewire-restarts).

**Private evidence · 23 December.** [Restart regression](../tests/production/restart.py) restarts a private server under the same authorised PID. One running service restored five racks and 39 saved routes with one link each. Two external links stayed absent. A late capture device returned with a different ID. The canvas subscription survived. A second restart without the canvas retained a deliberate stop, paused route and fault hold. Session bytes stayed unchanged across both restarts. Normal stop worked during an outage. The IPC regression accepts level updates with the same ticket and still rejects a revision gap.

**Desktop check outstanding.** At the next ordinary server restart, check systemd handover to a new PipeWire process, actual audio, layout, meters and routes. The private fixture does not emulate that handover or exercise the graphical window.

**Original incident · R08, R12 · 22 December 2026.** With Shoal running, the owner restarted PipeWire, pipewire-pulse and WirePlumber to reload `99-custom-sinks.conf` after removing three unused Master nodes. Shoal did not recover. **Retry (R)** reattaches the GUI to the service and did not restore audio. The logs do not establish which service or worker operation failed.

**Verified workaround.** Once PipeWire was back, the owner ran `shoal stop` then `shoal start`. All five racks resumed rendering. The live graph had 35 active links and four saved routes waiting for absent Chromium and Omaview streams. Revision 564 was unchanged. Use this workaround on older builds.

**Acceptance criteria**

- Detect loss of the PipeWire server with or without the GUI attached. Show the disconnected state, discard stale object identities and reconnect when the configured server returns.
- Rebind devices by stable identity, recreate healthy workers and restore saved routes once. Preserve deliberate stops, pauses, fault holds, external ownership and layout. Leave absent endpoints waiting. Avoid duplicate workers, duplicate links and session revision changes.
- Verify recovery without restarting Shoal or pressing **R**. If recovery cannot complete, identify the affected path and provide an actionable recovery step. Confirm that normal shutdown still works.
- Retain this incident as a regression case. Record the trigger, observed failure and verified recovery for future interruption reports. Update the owner guide with the supported behaviour and any remaining limits once verified.

## Shoal-managed virtual audio devices

**Priority 2 · Agreed next, pending review of recovery.** It would remove a desktop setup dependency for every application bus. Creating one live adapter looks straightforward. The larger task is keeping application destinations stable through login, upgrades, server loss and migration.

**Owner workflow.** In **Devices → New virtual device**, choose **Playback output** (e.g. Chrome Audio) or **Microphone** (e.g. Discord Microphone), enter a display name and create a stereo pair. Preview the stable PipeWire name and allow editing it before creation. Show the card once its real ports appear. Support renaming the display label without changing routing identity. Show affected clients, saved references and default status before removal. Keep external devices clearly labelled and outside these management actions.

**Proposed design**

- Store reusable definitions once in the user's XDG Shoal configuration, independently of sessions. Give each definition a UUID, stable node name, label, class and channel map. Sessions retain their existing virtual selectors and layout. A session switch or import must never silently create or remove desktop devices.
- Have the headless service request native PipeWire adapters using `support.null-audio-sink`. Playback exposes playback inputs and monitor outputs. Microphones expose input and capture ports. Check that the server permits creation and that WirePlumber exposes the expected ports and desktop choices. Avoid generating a replacement PipeWire drop-in.
- Prefer server-lifetime nodes so closing the GUI or upgrading Shoal leaves application targets present. Prototype ownership verification and cleanup first. Reuse only verified managed objects on reattach. A matching name alone never authorises adoption or deletion. Report collisions and missing capabilities without disturbing other devices. Provide explicit removal of managed objects, including before uninstall.
- Restore missing definitions once per server generation before resolving dependent routes. Preserve deliberate deletions. Check the login race with applications that start before Shoal. Keep Null Audio as this desktop's default for unassigned playback and preserve the existing capture default. Never silently choose a different physical output or change a user's later default choice.
- Set volume behaviour explicitly for new devices. Verify gain and mute on the actual outgoing samples for both classes, including independent microphones. Preserve imported monitor behaviour. Keep the [known driver and monitor timing findings](reports/D5-sinks.md) separate from functional acceptance.

**Migration and acceptance**

1. Preview a read-only inventory against the [external ownership requirement](../PROJECT.md#22-existing-audio-graph). The current drop-in has eight stereo sinks (`null_sink`, `games_sink`, `music_sink`, `desktop_sink`, `chrome_sink`, `discord_sink`, `slack_sink`, `recorder_sink`) and three stereo sources (`mic_sink`, `discord_mic_sink`, `transcribe_sink`). The historical Master nodes are gone. Preserve exact names, classes, labels, channel order and monitor options. Flag unsupported entries and conflicts before any handover.
2. Stage definitions as inactive while the external devices exist. Only after separate owner approval, back up the original file and arrange a controlled handover with the drop-in disabled. Verify external instances have gone before activating replacements. Never edit or destroy an external node. For rollback, deactivate managed definitions, remove only verified managed instances and restore the original drop-in and defaults.
3. Demonstrate creation and removal of a new bus without restarting PipeWire. With the old file absent and GUI closed, verify all eleven appear exactly once after login and server restart. Confirm Chrome playback, WoW and Omaview destination rules, Discord input/output, recording and transcription sources, saved positions and stereo links without repatching or rewriting sessions. Check that ordinary Shoal upgrades retain targets and that Carla can still use them. Leave migration optional for desktops that retain external definitions.
