# 012 · Everyday controls

29 December 2026 · R04–07, R14 · [Design](../design/parameters.md) · [Owner guide](../productionizing/owner.md#everyday-controls) · Core accepted · corrections awaiting desktop review

**Browse parameters…** opens a movable, resizable window for one processor. Search All, Pinned or Readings. The selected editor stays below the list when filtering or scrolling. Above 32 editable controls, the Inspector and processor cards start with the browser and pin count. Smaller processors retain their existing controls until the first pin.

Pins contain keys and optional aliases in display order. Readings can occupy any position and are labelled read-only. The first pin appears on a collapsed processor. Session and processor UUIDs and the descriptor signature guard the local file. A mismatched build leaves unmatched entries intact. Duplication snapshots the source layout and publishes independent copies after confirmation and observation of the copied processors. Inserting from the rack library starts fresh.

Only the GUI reads and writes these preferences. The browser uses the existing editor and complete control bank. Pinning leaves session data and audio processing unchanged. The existing feedback budget still limits available readings and formatted values. The [session and IPC capacity investigation](../roadmap.md#high-priority--session-and-ipc-capacity-investigation) remains separate.

## Verification

- The production library and binary suites passed, with fixture-dependent tests skipped. Production Clippy passed with warnings denied.
- Eight focused headless tests passed, including an opt-in read-only test against the local discovery cache. Pigments exposed 2,442 editable controls and 29 readings. Surge XT exposed 775 controls. Synthetic slider clicks on the final editable parameter produced the expected instance and key in each outgoing edit. The harness intercepted the command before dispatch. Mono Amplifier (LADSPA) and RNNoise (LV2) exposed one and four editable controls respectively, plus RNNoise latency.
- Narrow and wide layouts, Escape, keyboard pinning, View and Edit separation, selection during search, duplicate names, target loss, missing telemetry, changed signatures, preference reload, independent copies and unsupported file versions were checked. Pinning left the serialised session unchanged and queued no service command.
- At a 300-point list height, synthetic banks matching both instrument sizes drew at most 12 parameter rows on stationary frames and after scrolling. The previous Inspector built 32 rows per Pigments page or all 775 Surge XT rows. This compares layout work only. Closing the browser drops its search index and list.

## Acceptance corrections

**Last instrument.** The saved Keys graph was empty with MIDI still configured. A private PipeWire reproduction with Pigments showed a control watchdog quarantine about 0.8 seconds after removal. The worker disposed of the outgoing bridged plugin on its control thread after the audio swap. The previous loading allowance covered insertion and ended on receipt. The same bounded eight-second allowance now covers retirement through applied feedback. An idle swap can defer retirement until audio resumes. The worker drains retired instances before acknowledging completion. Normal watchdogs, binding checks, quarantine policy and mixer configuration remain in force. This does not clear existing holds.

**Patch synchronisation.** A real Pigments patch-arrow click was replayed under isolated Xvfb with private PipeWire and a temporary Wine overlay. The harness received the native snapshot, used the GUI debounce interval and submitted the same revision-checked edit. Times in seconds are single runs through the service reply, excluding final GUI redraw.

| Stage | Original | Corrected |
| --- | ---: | ---: |
| Click to snapshot | 0.64 | 0.61 |
| Debounce | 0.12 | 0.12 |
| Preview, verification and save | 6.72 | 4.15 |
| Total | 7.49 | 4.88 |

A repeat with the final kit took 5.11 seconds (0.60 to capture, 0.12 debounce, 4.39 to verify and save). Timing varies with the plugin and system load.

The old preparation path captured and restored a second representation that was discarded for native edits. The new path still validates the full bank and streams, checks bundle identity and restores and renders the exact editor snapshot in a fresh helper. Ordinary preparation retains both passes. Further reductions would require separate review of how to preserve verification while avoiding a fresh bridged instance on the critical path.

The editor signals capture before reading the bank. Shoal polls before flushing gestures, cancels stale drafts and pauses parameter editing through confirmation. A newer program supersedes queued scalar changes. Failures remain visible. Presentation preferences stay separate.

**Inspector.** Both modern formats show copyable identifiers and paths, port counts, saved stream sizes and separate port details. Large banks link to the Readings filter. Small banks keep inline diagnostics. Pinned readings use the same columns as controls. Both reorder handles are drawn without a font glyph. The selected browser heading exposes raw representation on hover.

**Regression checks.** The production test suites and Clippy passed with ten fixture-dependent tests ignored by the regular run. All ten focused parameter tests passed with the local catalogue enabled. Private Pigments removal and reinsertion retained the worker PID, MIDI route and external audio link with zero peaks on both empty outputs. The Surge XT fixture checks the same transition plus native patch saves and offline reopening. Headless tests cover drag ordering of a reading, compact expanded VST3 and CLAP diagnostics, superseded changes and confirmation.

## Owner acceptance

1. Open Keys and Pigments in View. Pin a cutoff, give it an alias, add Master Volume and a reading. Reorder in Pinned with the handle and keyboard. Compare the collapsed and expanded processor and Inspector. Check that scrolling leaves the graph alone.
2. Keep the native editor open while organising pins. Verify uninterrupted playback and unchanged service revision and worker generation. Enable editing and compare a value change in both directions. Load a different patch and check that the same pins show its values.
3. Reopen Shoal and restart the service using the usual workflow. Check aliases and order. Use a small effect in a stopped test rack to duplicate the processor and rack. Edit the copies independently and check the original. Two equivalent Pigments instances still exceed the session limit.
4. Check a missing build on a disposable session. Confirm pins remain recoverable when the original build returns. Compare idle and scrolling CPU on the desktop.

Native learning, portable layout templates and changes to state or transport require separate review.
