# Everyday controls for complex plugins

29 December 2026 · [Phase 1 delivered for review](../delivered/012-parameters.md) · [Charter](../../PROJECT.md#3-product-requirements) R04–07, R14 · [UI conventions](ui-conventions.md) · [Instrument evidence](../delivered/011-instruments.md)

**Only phase 1 is approved.** Let the user build a small panel for each processor and keep every supported parameter accessible. Keep today's complete control banks, editor protocol, state and audio path. Review native learning, transport optimisation and storage changes separately.

## What the user sees

In Keys, open Pigments and choose **Browse parameters…** beside **Open native editor…**. Search for `cutoff`, audition the relevant control using the existing value editor, pin it and optionally name it *Main filter*. Pin Master Volume and drag it above Main filter. Close the browser, change the patch in Pigments and return to the same two controls with their new values. Unpinning Main filter leaves its sound unchanged.

- **Inspector.** Show the ordered pins with the existing value, unit, precise input and pending/error behaviour. With no pins, show a short invitation to browse and a count. Keep presets and native editing directly accessible. Never guess the most musical controls from their names.
- **Processors.** Show the first pin when collapsed and the same ordered list when expanded. With no pins on a large instrument, show Browse instead of an arbitrary first parameter. Both surfaces share one selection and one edit transaction per parameter.
- **Browser.** Use a movable, resizable, non-modal window scoped to the named rack and processor. Show a virtualised list with pin, original name, alias, current value and available group or unit. Search names, aliases and IDs. Offer All, Pinned and Readings filters. Show a short stable ID beside duplicate names where grouping is insufficient. Readings are labelled read-only. Keep the selected editor outside the scrolling list so filtering cannot silently retarget an edit. Provide keyboard pin/unpin and move up/down alongside drag reorder. Follow graph input guards and Escape conventions. Close on target loss or session change.
- **Small plugins.** Retain the present inline and Inspector controls, including existing ordering, with no setup. Offer optional pinning and a way back to all controls. Start the browser-first layout above **32 editable controls** across formats, with an explicit All option. Treat 32 as a reviewable UI choice. Do not change the host's `large_bank()` test or deadlines.
- **Authority.** Browsing and local organisation are available in View. Changing sound still requires Edit. Show the plugin's own formatted value when current, otherwise label the raw scale or unavailable reading. Never invent a conversion. A saved target, temporary preview and confirmed value remain distinct.

## Three separate responsibilities

| Data | Authority and lifetime | Rule |
| --- | --- | --- |
| Complete hosted catalogue | Verified descriptor for the exact plugin build, including read-only parameters, ranges, flags and stable keys | Keep excluded MIDI mappings separate. A display filter never changes the signature, available controls or MIDI routing. |
| Everyday controls | Ordered local references to catalogue keys with optional aliases, per session and processor | No copied parameter values. Pins control presentation only. Presets change sound without replacing the panel. |
| Sound | Today, native state plus every editable value. Later, a verified native baseline plus intentional overrides where safe | A hidden value can still matter. A pinned value need never have been edited. Neither pinning nor learning creates an override. |

Use session UUID and processor UUID, guarded by format, plugin identity and verified build/signature. Resolve each parameter by the existing descriptor key. VST3 and CLAP use parameter IDs, LV2 uses its saved key, and LADSPA positional keys require the exact validated port layout. Names, aliases, visible order and page offsets have no authority. Bind browser actions to the current processor and descriptor revision. Invalidate cached rows and learn candidates on replacement or a reported catalogue change. Preserve unresolved pins for review after a missing or changed build. Never silently attach them to a similarly named control.

## Baseline before phase 1

- [Descriptor and snapshot validation](../../src/plugins.rs) requires exactly one valid value for each editable key, including in presets. The catalogue and each instance contain descriptors. [Session validation](../../src/session/mod.rs) charges the complete serialised modern instances, including presets, against 2 MiB combined. State is inline hex with integrity checks and a 384 KiB limit per stream. Two copies of the measured Pigments instance alone exceed that session budget.
- [Inspector](../../src/gui/mixer/studio.rs) and [expanded cards](../../src/gui/mixer/studio/card.rs) use [32-row pages](../../src/gui/mixer/studio/values.rs) only for VST3 above 1,024 total ports. The Inspector filters editable inputs. Expanded cards also include output readings. The collapsed card takes the first editable control. Surge XT misses the paging threshold. The [native host](../../src/ladspa/modern/host.cpp) currently budgets 128 formatted values and 256 feedback values across hosts per report. A late pin may lack native text even when visible.
- A scalar GUI edit identifies one key. [Worker dispatch](../../src/service/manager/muted/diagnostic.rs) compares prepared plans, skips unchanged jobs and sends a full JSON request for a changed plan, with one outstanding receipt and a 4 MiB frame ceiling. This is distinct from per-block DSP. [Live handover](../../src/ladspa/native.rs) reuses matching units, including acknowledged state published by the same instance. [Modern control slots](../../src/ladspa/modern/mod.rs) are ordered against the complete map. Substituting a sparse map could apply values to the wrong slots.
- At a plan swap the callback sets controls on the units. Each [VST3](../../src/ladspa/modern/vst.hpp) and [CLAP](../../src/ladspa/modern/clap.hpp) process call scans pending against previous values and queues changes. VST3 also scans applied values for controller synchronisation off the audio thread. Fewer visible controls alone save no DSP work.
- The [editor relay](../../src/gui/mixer/studio/native_editor.rs) reconciles against the full bank, coalesces scalar changes after 120 ms of quiet and handles program snapshots containing controls and opaque state together. A failed snapshot must stay visibly unsaved. [Service edits](../../src/service/manager/studio/mod.rs) save both parts in presets. VST3 restores component state, synchronises the controller and restores its separate stream. The host applies pending targets, skipping already matching inputs for MIDI-capable plugins. A current saved value alone cannot tell us whether the user deliberately overrode a patch.

## Measurements

Local Linux release build at `29c6d21e`. Pigments uses the owner's saved Keys instance read-only. Surge XT uses a freshly inserted VST3 in the private [instrument fixture](../../tests/owner/instrument.py). Both have no saved Shoal presets. Patch sizes vary. The Pigments raw count comes from the earlier discovery probe.

| Observation | Pigments | Surge XT |
| --- | ---: | ---: |
| Hosted non-audio parameters | 2,471 of 4,446 reported | 775 |
| Editable / read-only | 2,442 / 29 | 775 / 0 |
| Distinct editable names / matches for “cutoff” | 2,421 / 11 | 775 / 4 |
| Current Inspector | 77 pages | 775 rows |
| Descriptor / control map, bytes | 510,990 / 44,628 | 159,915 / 17,984 |
| Native streams, binary bytes | 146,586 + 146,586 | 52,001 |
| State as JSON, bytes | 586,562 | 104,111 |
| Complete compact instance, bytes | 1,142,281 | 282,111 |
| Representative worker frame, bytes | 1,144,058 | 283,906 |
| Clone instance / validate controls, µs | 304 / 746 | 91 / 150 |
| Encode / decode worker request, µs | 694 / 1,360 | 187 / 408 |
| Filter editable names for “cutoff”, µs | 54 | 23 |

I used the shipping Rust types and compact serde JSON. Each reconstructed diagnostic request used the saved plan, network, instance and resolved path at 48 kHz, no samples or restarts, generation 1, sequence 2 and zero masks. Frame sizes include the newline. Timings are medians from an optimised scratch harness with five warm-ups and 51 timed iterations per operation, including result disposal. Search follows the existing lowercase substring filter. These are local operation costs, excluding socket transit, disk writes, rendering and synthesis.

At 48 kHz with one process call per 1,024 frames, the parameter loop visits about 116,000 and 36,000 slots per second respectively. At 256 frames those counts quadruple. These counts estimate loop iterations only. The earlier active Keys sample attributed 36.25% of one logical CPU to the yabridge process and 0.50% to the worker. It cannot separate synthesis from bridge overhead. The control map is only 3.9% of the Pigments instance. Prioritise usability, then measure transport before changing what gets saved.

## Phases and acceptance gates

### 1. Browser and pins

Build one indexed view of the verified catalogue per descriptor, cache search text and render visible rows only. Reuse the existing parameter editor and validation. Save a versioned, size-bounded local file atomically as `parameter-pins.json` beside `interface.json`. The [current preferences reader](../../src/session/store.rs) rejects unknown fields. A separate file keeps older builds usable. Report write errors and preserve the last good file.

Pins survive GUI and service restarts, session and processor renames, and moves retaining identity. Duplicating a processor, nested rack or whole rack copies its ordered pins and aliases once. The copies are independent. Imported sessions and reusable rack insertions start without pins. Available read-only outputs may be pinned anywhere in the list. Phase 1 exports sound only. Portable control layouts can be reviewed later. No session schema, plugin fingerprint, cache, worker or audio changes.

**Accept when** the last editable parameter can be found and edited without paging on both instruments, duplicate names resolve correctly, and aliases, order and independent instances survive reopen. Pinning alone must leave session bytes, service revision, worker generation and native editor unchanged. Verify View, stopped racks, missing builds, narrow windows, keyboard navigation and a small LADSPA and LV2 effect. Compare scrolling and idle redraw with today's UI. No browser work while closed beyond rendering visible pins.

### 2. Learn and improve value feedback

Offer **Learn next control** for a specific open editor. Arm once, move a knob, preview the original name and value, then confirm the pin. The movement changes sound through normal editor behaviour. Cancelling Learn cancels selection only. Cancel on timeout, editor close, target change or generation change.

Start with VST3. Shoal currently discards begin/end gesture boundaries and forwards indexed scalar edits. Preserve gesture origin and identity across the relay before promising automatic identification. Suppress host echoes, MIDI, meters and bulk patch changes. For ambiguous gestures offer a short chooser or manual search. CLAP currently accepts parameter values without gesture provenance. Review CLAP and LV2 separately. Keep manual pinning universally available. Request native formatting for visible keys within a bounded control-thread budget, with fair sharing across processors.

**Accept when** a single gesture yields one correct candidate, host updates and patch loads never silently pin anything, and an unsupported editor explains the fallback. Verify a late-bank formatted value, live and stopped editor sync, and no additional sound edit from confirming a pin.

### 3. Optimise only measured bottlenecks

Profile scalar drags, patch changes and idle playback separately at 256 and 1,024 frames. Record bytes per edit, GUI frame times, worker preparation and callback tails, late cycles and xruns. First consider revision-based editor refresh and bounded scalar worker messages keyed to processor, generation, signature and base revision. Retain full resynchronisation after gaps, reconnects and structural changes. Only if callback measurements justify it, prepare dirty slots off-thread and use preallocated bounded updates with a full-bank fallback.

**Accept when** the targeted metric improves on repeat runs, stale updates cannot cross a replacement, and rapid edits preserve final values, tails, held notes and live DSP identity. No new callback allocation, locks, I/O or unbounded queues. Pin count must never govern processing.

### 4. Optional versioned persistence

Review separately if storage pressure warrants it. Consider sharing verified descriptors within a document before changing sound semantics. For capable plugins capture a verified native baseline, then record only later explicit overrides, including deliberate returns to defaults. On a patch change replace the baseline and retire earlier overrides atomically only after validation. Restore the baseline first, apply overrides and verify readback in a fresh instance. Retain complete banks for existing documents, missing or incomplete native state and parameter-only plugins. Never infer edit history by comparing values with factory defaults. If sparse storage is introduced, materialise a complete validated runtime bank before using the existing worker path. A partial map cannot safely feed its positional slot iteration.

**Accept when** legacy sessions load without rewriting, failed captures preserve the last good sound, and presets, previous saves, reusable racks and portable exports restore without the originating cache. Test non-parameter patch data, unchanged hidden controls, deliberate overrides, changed builds and rollback. Require explicit migration and a downgrade plan before adopting a new schema.
