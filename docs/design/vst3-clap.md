# M7 · VST3 and CLAP effects

23 December 2026 · Approved with refinements · [Implementation and review evidence](../delivered/006-vst3-clap.md)

[Roadmap](../roadmap.md) · [Charter](../../PROJECT.md#3-product-requirements) · [Earlier host survey](../discovery.md) · [Floating LV2 editors](../delivered/005-native-editors.md)

## Recommendation

Deliver both formats together as native Linux x86-64 audio effects. Start with VST3 ZamComp and ZamCompX2, then use a real CLAP effect to check which assumptions can be shared. Keep the current synchronous rack worker, session editor and plugin browser. Use separate adapters for each format's lifecycle and native window. No new daemon or user-selectable host mode.

The owner machine has 19 bundles in `/usr/lib/vst3` from the installed Zam collection and a nested Robotizer bundle under `~/.vst3`. No CLAP installation was evident in the common user and system directories or `CLAP_PATH`. This was a file inventory only. For CLAP, obtain a pinned Linux build of [Airwindows Consolidated](https://www.airwindows.com/consolidated/) in a private folder during implementation. Check availability, provenance and terms before use. Do not install a plugin into the owner's library for testing.

## What the owner will see

1. In a rack, open **+ Plugin** and search by name. One list shows format, maker, main channels, sidechain and editor support. Show identical names in different formats as separate choices. Existing LADSPA and LV2 instances keep their current format.
2. Choose a compatible effect. Preview its ports, optional inputs and any mapping that needs a decision. Keep existing connections until the replacement plan validates. Never connect a sidechain implicitly.
3. Adjust a generic control or choose **Open native editor…**. Show the plugin's unit and formatted value. Apply changes during a gesture where safe, then save once on release or after inactivity. Show pending, saved and refused changes distinctly. Saving a stopped rack leaves it stopped. A definite refusal restores the last confirmed controls and explains why. An uncertain write requires resynchronisation before another edit.
4. Save a named Shoal preset or reusable rack, close the GUI and reopen it. The same settings must survive a service restart. Missing binaries leave an identifiable placeholder with **Rescan** and **Locate** actions. Preserve the original state while unavailable.

## Host design and choices

| Area | Proposed approach |
| --- | --- |
| VST3 | Start with [vst3 0.3.0](https://docs.rs/vst3/0.3.0/vst3/) and the [Steinberg interfaces](https://github.com/steinbergmedia/vst3_pluginterfaces). Enumerate effect classes, handle separate and combined component/controller objects, negotiate buses, prepare processing and deliver normalised parameter queues. Keep original parameter IDs and component/controller state streams distinct. Handle edits, restarts, latency notifications and Linux run-loop callbacks on their required threads. |
| CLAP | Start with [clack-host 0.2.0](https://docs.rs/clack-host/0.2.0/clack_host/) and matching extensions. Enumerate factory entries, query audio ports and configurations, activate and start processing in order. Preserve native parameter ranges and stable IDs. Use [process events or flush](https://github.com/free-audio/clap/blob/main/include/clap/ext/params.h) at the appropriate lifecycle point. Support sleep, wake, main-thread requests, timers, dirty state and rescan requests. |
| Shared code | Reuse discovery, worker supervision, control transactions, graph compilation and diagnostics. Share validated descriptions and commands. Keep foreign objects, ABI calls and thread rules inside format adapters. Pin reviewed dependencies and document notices in the kit. |
| Alternatives | Compare [Effekt](https://docs.rs/effekt/0.1.0/effekt/) with defaults disabled against the same effects before writing substantial adapter code. Prefer it if it preserves bus identity, callback bounds, state, editor ownership and thread rules without a second processing graph. Retain Carla as a desktop fallback. Bringing its engine into Shoal would add another lifecycle and routing model. |

### Discovery and identity

Extend the existing disposable scanner and trusted folder preferences. Search standard Linux user and system locations, CLAP_PATH and explicit per-format overrides. Show which folders are active. Resolve aliases, bound recursion and treat each VST3 bundle as a unit. Support multiple IDs per module. Avoid loading foreign code into the service or main GUI. Probe with deadlines, bounded replies and fingerprint-based quarantine with explicit retry. Process isolation limits crashes and does not sandbox same-user code.

Store format plus VST3 class ID or CLAP plugin ID, verified build fingerprint, processor UUID, bus identity, ordered channel mapping and parameter IDs. Prefer stable port IDs. Where only indices exist, verify the saved layout before use. A changed binary requires compatibility review and fresh-instance restoration. Never resolve a collision by name, scan order or a path supplied in a session.

### Audio and persistence

- Extend `src/plugins.rs` beyond its LADSPA/LV2 descriptor assumptions. Separate audio buses from parameter metadata. The current 128-port descriptor limit must not force a large parameter bank into audio pins. Use bounded parameter pages, stable keys and format-appropriate precision. Keep existing graph limits and reject unsupported requirements before insertion.
- Extend `src/ladspa/main.rs` and `src/ladspa/native.rs` within the existing helper. Start with mono and stereo main buses, optional supported sidechains, planar float32 at the current 48 kHz and variable blocks up to 2,048 frames. Respect plugin thread affinity during creation, activation, processing, deactivation and destruction. Prepare buffers, event queues and mappings off the audio thread. No host allocations, waiting, disk access or GUI work in callbacks. Preserve floating-point headroom and existing numerical fault containment.
- Treat layout changes as graph transactions. Revalidate routes, reject cycles and preserve unaffected instances. Report plugin latency in frames and flag changes. Path measurement and compensation stay in the next roadmap item. Reject incompatible sample formats, mandatory event buses and unsupported layouts with a specific reason.
- Keep existing sessions readable without rewriting them. On first use of a new format, explain the schema change and retain the previous document. Store small, versioned references in JSON. For opaque state, use immutable content-addressed blobs in the XDG data library with explicit size limits, integrity checks and separate instance ownership. The current LV2 state limit is 32 KiB and service frames are bounded. Keep large blobs out of snapshots. Stage state before publishing its reference. Retain blobs referenced by previous sessions, presets and reusable racks. Portable export must include all referenced blobs and validate them on import. Plain existing JSON remains supported.
- Restore into a fresh helper before commit. For VST3 restore component state, synchronise the controller and restore its own state. For CLAP use the [state extension](https://github.com/free-audio/clap/blob/main/include/clap/ext/state.h). Verify readback before applying later explicit parameter edits. Do not overwrite a restored preset with stale cached controls. A parameter-only fallback is appropriate only when it can represent the requested change. Expose vendor presets where enumeration and restore work. Defer general vendor preset file conversion.

### Floating editors and the main compatibility risk

Reuse the GUI-owned editor process and window lifetime from delivery 005. Prefer an X11 child in a floating Shoal window through XWayland using [VST3 IPlugView](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/master/gui/iplugview.h) or the [CLAP GUI extension](https://github.com/free-audio/clap/blob/main/include/clap/ext/gui.h). Verify resize, scaling, focus, close and reopen. If XWayland is unavailable, explain the fallback without changing desktop sockets or configuration.

An isolated editor instance can diverge from the audio instance. Open it from the confirmed state and tag exchanges with processor identity, worker generation and revision. Send validated gestures in both directions and suppress echoes. For changes beyond parameters, capture a bounded state snapshot, restore and verify it in a disposable helper, then publish a prepared replacement. Preserve the previous audio plan if preparation fails. Reject stale replies. A plugin that needs direct access to the live instance, or cannot reliably transfer its edits, gets generic controls and a compatibility explanation. Identify any editor meters that lack live data. A helper crash must leave audio and the last confirmed state intact.

## Delivery order and acceptance

One implementation and one standard studio kit. These are internal work steps.

1. Prove the VST3 and CLAP adapter choices with real effects, including state recall and native windows. Decide the shared contract from both results. Record exact versions, licensing review and exclusions.
2. Integrate discovery, session and portable state handling, rack processing, generic controls and presets. Connect floating editors through those same transactions. Preserve the existing stop/install/start procedure.
3. Run focused regressions and demonstrate the following in a private copy. Review the candidate before installation. Owner acceptance follows ordinary desktop use.

| Check | Required result |
| --- | --- |
| ZamComp mono, ZamCompX2 stereo and one CLAP effect | Correct audio and channels, audible parameter change, latency reporting, generic edits and a working floating editor for at least one effect per format. Identify the exact binaries tested. |
| State and editing | Both directions agree after a drag, preset recall, duplication, stopped-rack edits and reopening. Exercise a state change beyond scalar values. Session restart and portable export/import preserve it. Independent instances stay independent. |
| Continuity | Headless startup works. Closing the GUI, losing an editor or rejecting an edit leaves the audio worker running. Repeated idle edits apply on the first callback. Existing LADSPA and LV2 sessions still load unchanged. |
| Failure | Scan timeout, missing or changed module, invalid state and worker loss give specific recovery steps. Only affected processing is contained. No unexpected dry audio, loss of saved state or automatic restart of held racks. |

## Review boundary

The approved design covers native Linux effects, live editor attachment where appropriate and portable state storage. Windows plugins, Wine/yabridge, vendor authorisation tools and the owner's Summit Audio licence are outside this proposal. Instruments, MIDI, embedded editors, the plugin laboratory and buffered execution retain their roadmap positions. Public D5 and historical PipeWire findings remain separate.
