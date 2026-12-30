# Native patch synchronisation · Phase 2 trial

30 December 2026 · [Design](native-patch-sync.md) · [Phase 1](native-patch-phase1.md) · [Roadmap](../roadmap.md)

**Review build `ab3513a0e0305be8` met the one-second target on both tested patch pairs.** The trial stays off by default. Only a service explicitly started with `SHOAL_LIVE_PATCH=1` can authorise it. No installation or startup configuration change was made.

Owner accepted after desktop testing of live volume and macro edits, rapid browsing, unrelated rack edits, editor closure during verification and verified restart. See the [subsequent compatibility investigation](pigments-parameters.md).

## Boundary and safety

- A bound, supervised modular instrument rack must have one VST3 processor with MIDI and editor evidence and one matching native host. The service admits a specific worker generation. Stopped racks, other formats, ambiguous ownership and multi-processor racks retain synchronous verification.
- On native program change the worker immediately invalidates old edits. It services editor events before collecting the bank on a subsequent tick. The private worker channel transfers the processor identity, build, program and edit revisions, streams and complete controls. The editor connection supplies progress hints. Capture errors guard controls until a valid capture. Stream, key, range and size checks remain in force.
- The Inspector, browser and processor cards overlay confirmed controls on the verified document. A scalar request carries the owner and base revisions. A preallocated single slot transfers the change to audio. Successful processing and controller reflection advance the edit revision. Native gestures coalesce by parameter. A later program supersedes outstanding gestures. Publishing a verified revision sends no old bank back to the instrument.
- The service keeps one latest candidate per owner within an 8 MiB encoded payload allowance plus one immutable in-flight candidate. This is a queue bound, not an RSS limit. After 120 ms of quiet the earliest eligible rack gets a fresh, disposable whole-rack restore and render check. One background verifier runs service-wide, separately from ordinary preparation, with the existing deadlines. Continuous editing can defer that rack's save until quiet.
- Promotion checks worker identity and generation, exact snapshot and revision, rack dependencies and build, then challenges the worker again. The single writer rechecks the disk base and validates the merged session. Only the affected processor's state and controls advance. Superseded successes and failures cannot publish, even after a return to an identical patch.
- **Phase 2 only · pending edits were volatile.** See [Phase 3 recovery](native-patch-phase3.md) for the current behaviour. Closing the editor leaves accepted work with the service. Verification failure preserves the running sound and last verified session and offers Retry verification. Worker loss or service restart discards uncommitted changes. Automatic startup, duplication and exports use verified content. There is no recovery checkpoint or session format change. While the trial owns a processor, conflicting processor and structural operations are guarded. Wait for verified save before stopping the rack to restructure it.

## Measurements

Private PipeWire, isolated Xvfb at 99 or above, software rendering, private temporary and network namespaces, read-only plugin files and a disposable Wine prefix overlay. Native editor clicks alternated next and previous between two supported selections per instrument, 21 changes each. This measures revisits and ordinary selection cost on running instruments. The first click includes no service startup and OS caches were left intact. Each verification used a new process.

Milliseconds, median / nearest-rank p95. First rows show individual first selections. Warm rows exclude the first. The live bank, edit and committed columns start at the click. Verification and publication are stage durations and cannot be added to those cumulative times.

| Instrument and sample | Live bank | Effective edit ACK | Verification | Publication | Committed |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pigments first | 561 | 711 | 1326 | 29.5 | 2254 |
| Pigments warm 20 | 508 / 558 | 655 / 704 | 1298 / 1348 | 31.3 / 34.2 | 2152 / 2233 |
| Pigments all 21 | 508 / 561 | **657 / 711** | 1300 / 1348 | 31.1 / 34.2 | 2157 / 2241 |
| Surge XT first | 256 | 355 | 119 | 13.8 | 616 |
| Surge XT warm 20 | 361.5 / 394 | 458.5 / 492 | 128 / 132 | 10.5 / 13.2 | 747.5 / 805 |
| Surge XT all 21 | 344 / 394 | **442 / 492** | 128 / 132 | 10.7 / 13.8 | 747 / 805 |

All 42 final attempts completed with stable worker PIDs and zero recorded late blocks. Worst edit ACK was 746 ms for Pigments and 532 ms for Surge XT. Phase 1's four-click synchronous samples used a different endpoint and lacked the immediate volume edit.

The test client timestamped the complete bank on the GUI canvas subscription, immediately sent the ordinary preview and revision-bound volume edit and waited for the worker-confirmed edit revision. It checked the saved status and read back the session value. With `SHOAL_PATCH_TIMINGS=1`, `live-verified` covers preparation through helper result and file checks. The final worker challenge precedes `live-publication`, which includes validation, commit and refresh. Canvas receipt is a proxy for display readiness. Pixel repaint and acoustic onset were not timed.

Repeated MIDI notes confirmed the effect independently. At commit the larger stereo peak for normalised volume 0 versus 0.75 was 0.000047–0.000098 versus 0.102–0.188 for Pigments and 0.000499–0.000740 versus 0.0239–0.0285 for Surge XT. The earlier ACK records processing success.

| Instrument | Service and reaped child CPU seconds / wall seconds | Service / worker / verifier peak RSS (KiB) |
| --- | ---: | ---: |
| Pigments | 6.39 / 45.80 | 49,692 / 29,184 / 28,476 |
| Surge XT | 3.89 / 15.24 | 26,376 / 87,652 / 46,492 |

Private procfs sampling every 20 ms observed at most one background verifier per service. CPU excludes still-running workers. Separate Wine and yabridge processes, Xvfb and the test client are outside these figures.

## Stress, failures and regression

- Paused and killed each verifier. The instrument stayed live, the previous saved processor survived and retry worked. With verification held, an unrelated tone rack muted, changed trim from −6 to −9 dB and unmuted in 221/207/198 ms with Pigments and 135/146/169 ms with Surge. Peaks went from 0.0887 through silence to 0.0628. Promotion preserved that trim.
- Four rapid alternating selections superseded the paused job. Pigments rejected an intervening capture as changed and accepted the final program. Stale releases failed. Consecutive acknowledged volume requests simulated a gesture (12 Pigments, six Surge). Closed the editor, resumed verification and checked only the latest value survived. Replacing the worker during another pending edit rejected the old ticket and restored the verified value. In a two-rack Surge run the stable rack committed during the fourth of 12 edits to its neighbour. The moving rack committed after quiet.
- An early Pigments burst tripped the 600 ms control watchdog when event dispatch and full-bank enumeration shared a tick. Splitting those steps fixed the reproducer without extending deadlines. One intermediate Pigments worker aborted with signal 6 during a rebuild. Cause unresolved, no recurrence on the matched final kit. One deliberately suspended Surge helper exceeded its two-second deadline and was reaped. The stress harness shortened the hold to test explicit failure separately. These development and fault-injection runs are outside the final timing series.
- Production library and binary tests passed (147 passed, 10 ignored). Production Clippy with warnings denied, formatting and studio/private-d5 build checks passed. The private Surge owner test ran with both `--editor` and `--live-patch`, including editor interaction, restore and changed-build checks. The paired timings and injected faults used additional disposable local harnesses. Unit coverage includes identical candidate revisits and presentation isolation.

Keep the [two plugin compatibility investigations](../roadmap.md#plugin-compatibility-follow-ups) separate. The tested selections cannot establish compatibility for every patch. Recovery storage and wider enablement require separate review.
