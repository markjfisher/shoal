# Native patch synchronisation · Phase 1 review

30 December 2026 · [Design and subsequent acceptance gates](native-patch-sync.md) · [Roadmap](../roadmap.md)

**Decision for review.** Keep the headless verifier for recognised VST3 editors. It removed about 2.04 seconds from median Pigments verification. Editing still waits for verification and publication. No background jobs, recovery files, session schema changes or installation were introduced.

## Capture reliability

Five consecutive next-patch clicks per instrument, first on the previous release and then on the changed build, reproduced both third-click failures. On **each** build four changes per instrument saved. The same third change failed and the following two succeeded. The editor stayed open and the worker retained its PID on the changed build.

- **Pigments.** The worker sent a complete snapshot. Its VST3 controller returned a fractional normalised value for `param-1728`, advertised as a one-step switch. It was still fractional after conversion to Shoal's float precision. Two extra captures of that live instance, spaced by at least 650 ms, reproduced the mismatch. The evidence points to a persistent discrepancy between declared metadata and controller output, upstream of bank validation. It does not distinguish vendor code from bridge behaviour. There is no evidence that waiting longer would fix it. Keep the rejection and identify the parameter and expected type. Coercing the value could silently change the sound.
- **Surge XT.** The component attempted to write beyond the 384 KiB stream bound. The host sent a capture failure after the syncing notification. The original timing harness waited for a successful packet and discarded the error. The GUI already handles this error. Identify the stream in the diagnostic and stop the test on explicit failure. Keep the stream limit. Include this example in the separate [capacity study](../roadmap.md#high-priority--session-and-ipc-capacity-investigation).
- Neither failed candidate reached verification. These patches can play live while remaining **unsaved**. Subsequent scalar gestures must not leak into the previous program. Tests cover this guard, rejection and recovery on the next complete valid snapshot. No claim of general capture coherence follows from these two diagnoses.

## Verification boundary

Only the disposable `verify-editor` operation can omit VST3 view construction, and only with affirmative editor evidence in the catalogued descriptor. Discovery, insertion, live workers, stopped editors, actual editor opening, missing or negative evidence and other formats retain the original full path. The comparison uses the discovery editor bit locally. It never updates the catalogue. The helper still checks the bundle fingerprint, class, complete processing descriptor, component and controller restore, activation and full rack render. A mismatch fails closed. No failed job is automatically retried with weaker checks. The service still checks paths, tickets and the session base before synchronous publication.

Set `SHOAL_FULL_VST3_PROBE=1` on the launching service to force the previous path for compatibility testing. Unset it to restore the default. Set `SHOAL_PATCH_TIMINGS=1` on the GUI and service to emit monotonic microsecond intervals to their respective stderr streams. The GUI measures observed capture notification to packet or error, validation, debounce including queue waits, and dispatch to observed confirmation. The service measures preparation through disposal and completion checks through publication. Direct helper tests additionally report view probing, split controller status, preparation and rendering. Supervised helper stderr stays disconnected. The timing records contain no identities, values, patch contents or paths.

## Paired verification results

Twenty fresh processes **per mode per row**, alternating which mode ran first. Each pair used the same validated payload from a private session or prepared effect. The control forced the full probe on the same instrumented release build. The final refactor isolated the one-shot verification branch and was regression-tested separately. Both modes restored and rendered. Times are from process launch through receipt of the verification result, excluding teardown. Each cell is p50 / p95, using the midpoint median and nearest-rank p95.

| VST3 configuration | Full probe, ms | Headless, ms | Failures |
| --- | ---: | ---: | ---: |
| Pigments via yabridge | 3,152 / 3,213 | 1,107 / 1,118 | 0 / 40 |
| Surge XT | 202 / 205 | 112 / 113 | 0 / 40 |
| ZamCompX2 | 3.46 / 3.80 | 3.39 / 3.74 | 0 / 40 |
| Surge XT → ZamCompX2 | 205 / 207 | 114 / 115 | 0 / 40 |

ZamCompX2 and Surge exposed separate controllers. ZamCompX2 supplied component state only, exercising component-to-controller synchronisation. Pigments supplied both streams. Both units in the modular rack were still prepared. ZamCompX2's view probe was already negligible.

| VST3 configuration | Full CPU ms | Headless CPU ms | Full peak RSS MiB | Headless peak RSS MiB |
| --- | ---: | ---: | ---: | ---: |
| Pigments | 4,613 / 4,693 | 1,383 / 1,414 | 2,267 / 2,268 | 763 / 769 |
| Surge XT | 205 / 208 | 114 / 115 | 64 / 65 | 52 / 52 |
| ZamCompX2 | 3.77 / 4.23 | 3.71 / 4.10 | 52 / 52 | 52 / 52 |
| Surge XT → ZamCompX2 | 207 / 209 | 116 / 118 | 66 / 66 | 52 / 52 |

Linux `wait4` user plus system CPU and high-water RSS through normal helper exit include accounted child work. CPU can exceed wall time. RSS includes the launcher's inherited footprint, which limits small comparisons. These figures do not measure total desktop memory, resident Wine services or the live DSP callback. The instrument was warm, each verifier fresh, discovery cached and OS caches untouched. The [original cold start observations](native-patch-sync.md#measurements-before-phase-1) still apply to insertion.

## Interaction and regression checks

Real native clicks under isolated Xvfb, private PipeWire and a temporary Wine overlay. The harness observed the packet, sealed the streams, waited the GUI's 120 ms and submitted the revision-checked service edit. Four successful changes per instrument per build. With four samples p95 is simply the slowest observation.

| Click to service reply, ms | Previous p50 / p95 | Changed p50 / p95 |
| --- | ---: | ---: |
| Pigments | 3,698 / 4,171 | 1,655 / 1,835 |
| Surge XT | 508 / 603 | 477 / 518 |

Capture and event timing vary. The service reply excludes the final GUI refresh, worker acknowledgement and audible response. **The sub-second live editing target remains open.** The single preparation slot still refuses unrelated mutations. The Phase 2 gates explicitly cover mute and volume availability, sustained gestures, rapid browsing, starvation and stale publication.

Production library and binary tests, warnings-as-errors Clippy, the studio-only helper check, optional owner catalogue and yabridge fingerprint tests, native alignment, real VST3/CLAP handover and latency lifecycle checks passed. The isolated graphical Surge test exercised both probe modes, changed fingerprint and descriptor rejection, stereo playback, note release, repaint, three successful program saves, scene selection and offline reopening. Initial Xvfb startup failed in the NVIDIA EGL path. The graphical checks passed with software Mesa scoped to the private server.
