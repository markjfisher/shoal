# 015 · Studio IPC efficiency

30 December 2026 · R05, R08, R12 · [Capacity design](../design/studio-capacity.md) · [Roadmap](../roadmap.md)

**Stage 2 accepted on 31 December 2026.** The owner installed and tested the kit on the desktop and confirmed normal operation. [Stage 3](016-session-capacity.md) supersedes the storage and reconstruction limits below.

During Stage 2 the 4 MiB IPC frame ceiling, 2 MiB aggregate modern plugin limit, session files, recovery policy and live patch capability gate stayed unchanged. Use matching GUI and service binaries for the new canvas protocol.

## What travels over IPC

- Routine canvas replies carry layout, routing, processor identities, current controls, state sizes, preset names and content references. The manager reuses the projection of the committed revision and checks drafts separately.
- On first connection and when references change, the subscription thread requests missing descriptors, preset controls and state in bounded pages. It checks service identity, session, revision and content digests, reconstructs repeated streams and validates the complete document before publishing it to the GUI. Saved descriptors remain usable when a plugin is absent. A reconnect starts fresh.
- The GUI loads all missing parts needed for a complete editable session, including presets, before presenting that revision. This keeps history, duplication, reusable racks and preset previews intact. Opening the inspector requires no additional round trip. Unused entries are evicted. The 8 MiB reconstruction budget accounts for repeated content. Review this budget before raising storage limits.
- Layout edits omit processing chains. Modular edits reference unchanged members under the existing revision and ticket checks. The service restores exact retained members, including presets. New or restored members can still travel in full.
- Processing jobs omit saved preset libraries. A single ordinary control change can use a small worker request when the rest of the job matches exactly. The worker checks rack, generation, sequence, processor, prior value and new value before applying through the normal control path. Other changes retain full requests. Live patch ownership and verification use their existing protocol.

## Private measurements

Compared the previous kit at `ddfb19e9` with the Stage 2 build. Sizes include the newline. Private PipeWire, isolated Xvfb and a disposable Wine overlay kept the desktop service and studio untouched.

| Pigments on the private service | Before | Stage 2 |
| --- | ---: | ---: |
| Routine canvas, five equal samples (bytes) | 1,243,773 | 104,429 |
| Canvas after saving one preset (bytes) | 1,917,038 | 104,579 |
| Six scalar publications, median including preview ticket (ms) | 37.45 | 34.76 |
| Service peak RSS (KiB) | 37,640 | 33,356 |

The worker acknowledged adjustments and the saved preset applied. These short runs establish comparable publication times. They do not establish a durable save speedup. Single-plugin canvas sizes in bytes were 56,458 for Jun-6 V, 51,928 for Chorus JUN-6, 52,203 for Rev PLATE-140, 66,414 for Mini V4, 55,028 for Piano V3, 68,421 for CS-80 V4 and 74,164 for DX7 V. All eight instruments and effects bound individually.

### Codec and request measurements

Release Rust harness, 11-run medians. Reprojected the same captured Pigments data with compact JSON and a copy of current settings as the optional preset. Canvas timings cover JSON value encoding and parsing. Worker timings use typed requests and exclude execution. Request sizes depend on paths and identifiers.

| Pigments | Before | Stage 2 |
| --- | ---: | ---: |
| Routine encode / parse (ms) | 0.833 / 2.452 | 0.112 / 0.556 |
| With one preset, encode / parse (ms) | 1.127 / 3.141 | 0.108 / 0.559 |
| Parse through validated session, warm, one preset (ms) | 6.618 | 3.626 |
| Preparation without presets (bytes) | 1,178,450 | 1,178,450 |
| Preparation with one preset (bytes) | 1,844,057 | 1,178,450 |
| Preparation with one preset, encode / parse (ms) | 0.965 / 1.588 | 0.701 / 1.332 |
| GUI scalar request (bytes) | 335 | 335 |
| Worker scalar request with one preset (bytes) | 1,844,051 | 212 |
| Graph edit retaining the processor with one preset (bytes) | 1,932,446 | 1,198 |

First attachment added 829,051 bytes of detail replies for this capture with or without the identical preset. Unchanged references needed zero further detail bytes. Distinct snapshots and changed native state require additional transfers.

### Constructed studio

Rebuilt the investigation workload using fresh Pigments data, installed Surge XT metadata, ten distinct Zam VST3 effects distributed 2/2/2/2/2/0 across six racks and ten presets per instrument. Synthetic distinct streams used representative lengths, including matching Pigments stream pairs and a 446,100-byte Surge component. The outer status and graph were held constant. This is a sizing model. The 34,618,409-byte document exceeds current admission limits. No full GUI reconstruction, six-rack playback or large-session persistence was attempted.

| Model | Before | Stage 2 |
| --- | ---: | ---: |
| Routine canvas (bytes) | 35,090,120 | 325,619 |
| Canvas encode / parse (ms) | 30.032 / 30.400 | 0.338 / 1.678 |
| Uncached canvas construction (ms) | 22.047 | 31.336 |
| Separate benchmark process peak RSS (KiB) | 223,864 | 85,404 |
| Four Pigments preparation requests, range (bytes each) | 7,668,399–7,697,839 | 1,161,593–1,166,307 |
| First Pigments preparation encode / parse (ms) | 5.547 / 4.912 | 0.720 / 1.286 |
| Surge preparation, large / ordinary (bytes) | 2,339,624 / 1,548,053 | 1,079,372 / 287,801 |
| First retained graph edit (bytes) | 7,801,688 | 1,302 |

Hashing costs more on a new revision. Reusing the committed projection avoids this work on repeated polls. Recheck publication latency and memory at larger limits before enabling larger sessions.

## Regression evidence and owner checks

The production library and binary suites passed 161 tests with ten ignored by default. The separate effect handover fixture passed. Focused tests cover stale or corrupt replies, reconnects, paging, exact stream sharing, retained presets, layout safety and scalar predecessor checks. Formatting and production Clippy passed.

A debug GUI driver measured receive, egui work and dispatch over 1,094 frames per build with three native editors. Median / p95 went from 1.246 / 2.425 ms to 1.203 / 2.515 ms. Peak driver RSS went from 38,452 to 38,140 KiB. Frame sleep, compositing, GPU and plugin processes are excluded. GUI times were similar and varied with machine load.

The following workflows formed the desktop checklist.

1. Open Pigments, adjust a pinned control, save and apply a preset. Reconnect and check parameter details, presets and layout.
2. Change a Jun-6 V patch, adjust volume during verification and insert Chorus JUN-6 then Rev PLATE-140. Rewire and remove effects back to the instrument. Private checks retained the worker, sustained voice, acknowledged volume and external links. An invalid cable left the graph intact.
3. With all three editors open, return to the system graph and alternate adjustments. Six private gestures changed only the intended controls. After a private service restart all three control regions matched the saved positions. In a separate run, removing Rev PLATE-140 left both retained editors and another rack's ZamComp window intact.
