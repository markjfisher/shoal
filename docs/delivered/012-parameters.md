# 012 · Everyday controls

29 December 2026 · R04–07, R14 · [Design](../design/parameters.md) · [Owner guide](../productionizing/owner.md#everyday-controls) · Desktop acceptance pending

**Browse parameters…** opens a movable, resizable window for one processor. Search All, Pinned or Readings. The selected editor stays below the list when filtering or scrolling. Above 32 editable controls, the Inspector and processor cards start with the browser and pin count. Smaller processors retain their existing controls until the first pin.

Pins contain keys and optional aliases in display order. Readings can occupy any position and are labelled read-only. The first pin appears on a collapsed processor. Session and processor UUIDs and the descriptor signature guard the local file. A mismatched build leaves unmatched entries intact. Duplication snapshots the source layout and publishes independent copies after confirmation and observation of the copied processors. Inserting from the rack library starts fresh.

Only the GUI reads and writes these preferences. The browser uses the existing editor and complete control bank. The session schema, plugin validation, native relay, worker protocol and renderer are unchanged. The existing feedback budget still limits available readings and formatted values. The [session and IPC capacity investigation](../roadmap.md#high-priority--session-and-ipc-capacity-investigation) remains separate.

## Verification

- The production library and binary suites passed, with fixture-dependent tests skipped. Production Clippy passed with warnings denied.
- Eight focused headless tests passed, including an opt-in read-only test against the local discovery cache. Pigments exposed 2,442 editable controls and 29 readings. Surge XT exposed 775 controls. Synthetic slider clicks on the final editable parameter produced the expected instance and key in each outgoing edit. The harness intercepted the command before dispatch. Mono Amplifier (LADSPA) and RNNoise (LV2) exposed one and four editable controls respectively, plus RNNoise latency.
- Narrow and wide layouts, Escape, keyboard pinning, View and Edit separation, selection during search, duplicate names, target loss, missing telemetry, changed signatures, preference reload, independent copies and unsupported file versions were checked. Pinning left the serialised session unchanged and queued no service command.
- At a 300-point list height, synthetic banks matching both instrument sizes drew at most 12 parameter rows on stationary frames and after scrolling. The previous Inspector built 32 rows per Pigments page or all 775 Surge XT rows. This compares layout work only. Closing the browser drops its search index and list.

## Owner acceptance

1. Open Keys and Pigments in View. Pin a cutoff, give it an alias, add Master Volume and a reading. Reorder in Pinned with the handle and keyboard. Compare the collapsed and expanded processor and Inspector. Check that scrolling leaves the graph alone.
2. Keep the native editor open while organising pins. Verify uninterrupted playback and unchanged service revision and worker generation. Enable editing and compare a value change in both directions. Load a different patch and check that the same pins show its values.
3. Reopen Shoal and restart the service using the usual workflow. Check aliases and order. Use a small effect in a stopped test rack to duplicate the processor and rack. Edit the copies independently and check the original. Two equivalent Pigments instances still exceed the session limit.
4. Check a missing build on a disposable session. Confirm pins remain recoverable when the original build returns. Compare idle and scrolling CPU on the desktop.

Native learning, portable layout templates and changes to state or transport require separate review.
