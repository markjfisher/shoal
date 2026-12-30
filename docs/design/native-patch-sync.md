# Native patch synchronisation and fresh-instance verification

30 December 2026 · Direction approved · [Phase 1 accepted](native-patch-phase1.md) · [Phase 2 accepted](native-patch-phase2.md) · [Phase 3 recovery](native-patch-phase3.md) · [Roadmap](../roadmap.md) · [Everyday controls](../delivered/012-parameters.md)

**Recommendation.** Let a running instrument confirm its current patch and accept edits independently of the check that proves Shoal can reload that patch. Give the service responsibility for retaining the latest candidate and verifying it in a disposable process. Only a verified commit changes what starts automatically. Keep the current whole-rack test initially.

## Why editing waits

The following trace describes the baseline before Phase 1. The [verifier review](native-patch-phase1.md#verification-boundary) records the current view-probing policy.

The [charter](../../PROJECT.md#3-product-requirements) requires responsive processing, GUI-independent service operation, applied feedback and recovery (R03–08, R11–14). The [original hosting design](vst3-clap.md#audio-and-persistence) explicitly requires a fresh restore before commit. [Delivery 006](../delivered/006-vst3-clap.md#persistence-and-limits) attaches supported editors to the running instance. By the time Shoal sees a native program change, the instrument has already changed sound.

1. The [worker host](../../src/ladspa/modern/host.cpp) signals capture, saves opaque streams and reads every editable parameter. The [GUI](../../src/gui/mixer/studio/native_editor.rs) drops stale queued gestures, seals and validates the full snapshot and waits for 120 ms of quiet. It suppresses control replay while saving and waits for matching state **and** controls in the service document. Pins affect presentation only.
2. The [manager](../../src/service/manager/studio/mod.rs) validates the bank and paths and retains a draft, ticket and client reference. One service-wide preparation slot guards mutations. The [runner](../../src/service/manager/studio/runner.rs) checks file stamps around the job. The [helper](../../src/ladspa/main.rs) independently fingerprints the plugin, checks the descriptor, restores the exact editor payload and renders one window. Normal insertion also captures and tests a second representation. Editor verification already skips that second pass.
3. The [VST3 host](../../src/ladspa/modern/vst.hpp) creates and releases an editor view to check X11 support even in the headless verifier. It restores component state, synchronises the controller and restores separate controller state where present. The host reads controls back and reconciles differences. A successful render demonstrates bounded restore and processing under test conditions. It cannot prove identical sound, correct vendor resources or equality of every opaque internal value.
4. Completion rechecks client, expected state, fixture, service health and paths. [Publication](../../src/service/manager/parameters.rs) checks the draft and [session store](../../src/session/store.rs) checks the disk base, validates, writes, syncs, backs up and atomically replaces the session. The reply precedes GUI observation and may precede worker acknowledgement. The live worker can recognise its own streams in a four-entry, ten-second history. That history cannot establish freshness across arbitrary delays, repeated identical patches or multiple edits.

## Measurements before Phase 1

The [owner baseline](../delivered/012-parameters.md#acceptance-corrections) was **5.11 s** (600 ms capture, 120 ms debounce, 4,390 ms verification and save). The following are fresh measurements of the same architecture. Differences from that run are variability. No optimisation was applied.

Temporary release-build timing probes on the Phase 1 sources at `60885b03`, private PipeWire and Xvfb, cached discovery, isolated Wine overlay, installed bundles mounted read-only and disposable Btrfs sessions. A harness clicked real VST3 native patch arrows, received and sealed the snapshot, waited 120 ms, obtained a preview ticket, issued the framed plugin edit and compared saved streams on disk. The harness substitutes for the Shoal GUI. Timings include instrumentation and scheduling. Python parsing, CLI preview and socket work differ from desktop GUI overhead.

| Click to service reply, ms | Fresh studio A | Fresh studio B | Fresh studio C |
| --- | --- | --- | --- |
| Pigments via yabridge | 4,256 → 4,039 | 4,093 → 3,852 → 3,678 → 3,627 | 4,121 → 3,730 |
| Surge XT native | 579 → 721 | 579 → 662 | 587 → 648 |

Each row shows successful changes in order. First module load through factory acquisition during **cold insertion** took 547–555 ms for Pigments and 22–25 ms for Surge across the three private starts. No OS cache flush. Insertion prepares two instances and is a different operation. Even the first patch uses a **warm** live instrument and, for Pigments, an existing Wine environment. Every verification still starts a fresh helper and plugin. Module timings include loading and bridge initialisation through the factory. Later plugin calls also cross the bridge. These measurements cannot isolate Wine CPU or attribute the difference between instruments solely to Wine.

Median wall times in milliseconds, eight Pigments and six Surge saves. The indented work is included in the totals. Medians need not sum. View and initial state detail use the later probes in B and C only (six and four saves).

| Stage | Pigments | Surge XT |
| --- | ---: | ---: |
| **Click to full snapshot received** | **382** | **242** |
| ↳ Click to host capture start, including plugin response and event loop | 221 | 240 |
| ↳ Native stream capture and encoding | 120 | 1.1 |
| ↳ Read editable bank and build values | 29 | 0.18 |
| ↳ Finish packet and deliver | 1.3 | 0.29 |
| Parse and seal in harness | 1.5 | 0.4 |
| Debounce | 120 | 120 |
| **Preview through save reply** | **3,434** | **253** |
| ↳ Preview and request assembly | 31 | 16 |
| ↳ Framing through manager entry | 11 | 7 |
| ↳ Snapshot check through draft and path checks | 13 | 5 |
| **Helper launch through service disposal** | **3,354** | **214** |
| ↳ Spawn to decoded job, including overlapping IPC | 4.7 | 2.9 |
| ↳ Bundle hash including bridged Windows target where applicable | 15 | 13 |
| ↳ Module load through factory | 83 | 23 |
| ↳ Create and initialise component, controller and handler | 791 | 65 |
| ↳ Initial state query and controller sync | 23 | 1.7 |
| ↳ **Create, query and release editor view** | **1,896** | **89** |
| ↳ Bus setup | 0.23 | 0.07 |
| ↳ MIDI mapping / parameter descriptors and initial values | 24 / 24 | 0.02 / 0.64 |
| ↳ End of descriptor enumeration to restore start | 11 | 2.7 |
| ↳ Restore captured streams | 253 | 2.3 |
| ↳ Readback and apply differences / activation | 21 / 47 | 0.06 / 0.14 |
| ↳ Render window including feedback | 33 | 1.8 |
| ↳ Result transfer through IPC read | 0.04 | 0.03 |
| ↳ Drop runner and reap direct child | 12 | 8.5 |
| Completion and path revalidation before save | 13 | 4.6 |
| **Disk base check through durable session** | **14** | **5.6** |
| ↳ Base reload, compare and clone | 4.2 | 1.2 |
| ↳ Session validation / encode and temporary file setup | 1.6 / 1.7 | 0.42 / 0.55 |
| ↳ Write and file sync / backup, rename and directory syncs | 5.4 / 1.0 | 2.4 / 1.0 |
| **Click to durable session** | **3,945** | **617** |
| **Click to reply** | **3,945** | **618** |

Spawn to helper main was about 2 ms each. Job serialisation and pipe write overlapped startup (2.6 / 2.2 ms). Stamp checks each took about 0.1 ms or less. Teardown measures the service wait, including its bounded child cleanup, and excludes any continuing Wine processes.

**Editability.** In C, the first non-pending status with the committed revision was observed at 4,155 and 3,767 ms for Pigments and 604 and 662 ms for Surge. Immediately following the second observation, a Master Volume edit and a Surge macro edit respectively received successful save replies at **3,824 and 689 ms** from patch click. These are service-level edit probes. They exclude GUI repaint and do not establish the first audible sample or earliest possible edit. The prior 600 ms capture and these 321–394 ms Pigments captures suggest room for a sub-second live path. That target remains unproven.

**Scope and contention.** A separate Surge → ZamCompX2 graph prepared both units on each Surge change (two runs, 215 ms helper time each, 588 and 715 ms click to reply). Single-instrument graphs prepared one. Modular verification includes the entire processor list. The non-network branch can select one. No second Pigments instance was needed. During one save per instrument, a separate rack preview succeeded but its mute commit returned code 3, “Preparing plugin · retry after confirmation”, after 30 / 24 ms including preview. The other worker stayed bound with the same PID, advancing samples and zero reported late blocks. Some private receiver runs logged PipeWire buffer warnings. These counters alone cannot certify glitch-free audio.

**Unsuccessful trials.** A third forward Pigments change in A failed snapshot validation before helper launch despite matching counts. A third forward Surge click in A and in the two-processor test reached capture but produced no complete packet within 400 messages. These are excluded from successful timings. The harness did not classify every intervening notification or identify an offending key. Reproduce with per-stage failure reasons before attributing either to the plugin. Never silently relax validation to meet a timing goal.

## Proposed ownership and ordering

Track three independent facts per processor. Show these in the Inspector, native editor status and on reconnect. Keep the ordinary session revision for committed document changes.

| Fact | Evidence | User-facing meaning |
| --- | --- | --- |
| Live | Running worker confirms a coherent bank and latest applied edits | **Live · saving**. Controls follow what is playing. |
| Pending | Service has atomically written and synced a recovery candidate | **Recovery copy saved · verifying**. Restart still uses the last verified session. |
| Verified and committed | Fresh restore and render passed for this exact candidate, then the session publication completed durably | **Saved**. This revision can start automatically. |

**Live path.** Assign a service/session epoch, rack and processor UUID, worker generation, instance generation, plugin build and descriptor identity, and monotonically increasing program and edit sequences. A new dirty notification immediately fences previous gestures, even before capture finishes. Show **Capturing patch** and disable only affected controls. Obtain a worker-confirmed capture over the supervised control channel. A GUI relay alone cannot attest that bytes are current. Bind the streams and complete bank together by digest and sequence. If another change occurs during capture, discard the torn result and recapture. Validate identity, keys, ranges, stream integrity, paths and bounds off the audio thread. Replace the bank in one update. Keep pins, aliases and order untouched. If authenticity or coherence is unavailable, keep the existing guarded path.

Unlock editing on live confirmation, before debounce, disk or helper work. A scalar gesture carries its base program and edit sequence. Apply only the changed keys to the same instance, reject outdated requests at the worker, and acknowledge actual application. Show requested values as pending until acknowledged. Reconcile native gestures and Shoal edits in the same order, suppress echoes and recapture when opaque changes are signalled. Never replay the previous bank into a new patch. Keep plugin calls on their required threads and use bounded preallocated audio handoff. Keep the current offline path for stopped racks.

**Durability.** After a short coalescing interval, persist the latest complete capture plus acknowledged edits in a service-owned, private recovery file. Use existing validated representations, limits and atomic file and directory sync discipline. Bind it to the verified base, session identity and processing context. Keep a single latest checkpoint per affected rack with a global byte budget. Serialise writes and check the newest sequence before rename. Bound checkpoint deferral during continuous browsing, for example one second after the first coherent unsaved change. Show any newer unsynced edits separately. A crash before sync can lose that interval. Disk full, oversize or uncertain publication must be visible and must never advance the saved indicator.

**Verification.** Start with one disposable job service-wide outside the interactive preparation slot. Keep one replaceable latest candidate per affected rack and a bounded fair queue. Coalesce after 120 ms of quiet. Let a running job finish within the existing deadline or reap it safely. Never queue every intermediate patch. Apply backpressure visibly if the budget is exhausted. Keep ordinary mutation tickets and the single session writer. Allow unrelated edits during verification. Serialise conflicting structural changes with an explicit wait or discard decision. Ensure unrelated updates sent to the worker retain live pending state.

Bind the result to the exact immutable candidate, including controls, streams, rack topology, other processors, rate, bus layout, build fingerprints and base identities. A scalar edit during verification updates live state and supersedes the candidate. Initially verify the final combined snapshot again after quiet. Optimising scalar-only changes can wait. Reject stale results, including stale failures and A → B → A replies. On success merge only the verified changes onto the latest compatible session under the writer lock. Recheck live ownership, sequence, paths, disk base, limits and dependencies. Invalidate and reprepare if context changed. Never publish a captured whole-session draft over intervening edits. Acknowledge persistence without reloading the live instance or applying old controls. Retire only the matching recovery record after durable publication. Backups, presets, duplication and exports use verified content or explicitly wait for verification.

**Failure and lifecycle.** Report **Live · verification failed** with reason and Retry. Keep the working instrument, its editor and routes intact. Offer an explicit return to the last verified sound. Continue enforcing independent live faults and quarantine. A capture failure leaves unknown controls guarded and offers recapture. Distinguish verification failure, write failure and durability unknown. A failed check must never replace the verified session or rotate its backup.

Closing the editor requests a final capture and service handoff. Acknowledge ownership before claiming the user can close safely. Continue accepted jobs without a GUI client. On orderly stop flush the newest coherent checkpoint within a bounded deadline. On restart or worker loss, start the verified session and report any pending recovery separately. Validate recovery records as untrusted input. Ignore already committed records by identity and digest, reject corrupt or incompatible records, and require fresh verification and explicit recovery before activation. Never loop through a crashing candidate at startup. An old worker result cannot authorise a new instance. Keep the existing previous-save recovery path for a damaged session.

## Alternatives and decision points

| Option | Assessment |
| --- | --- |
| Shorter debounce, faster encoding or cached hashes | Too little measured benefit. Retain independent runtime fingerprinting including the Windows target and pre/post checks. |
| Avoid probing VST3 views during offline verification | Largest local saving to investigate. The current descriptor equality check includes editor capability. Separate evidence for that capability from the processing signature only after proving compatibility. Keep probing at discovery and real editor open, preserve all processing checks and fall back on uncertainty. Removing the measured view interval alone would still leave Pigments above one second. |
| Verify only the edited unit | Safe as an early rejection check. Full modular render also exercises neighbours, nested topology, buses, latency and numerical interactions. Keep it for promotion unless equivalent coverage can be demonstrated. A single-unit rack already has little to gain. |
| Reuse a warm helper or plugin | A reused instance can hide missing state. A loaded module can carry globals across attempts and changes crash containment. Keep fresh processes and instances. Reuse immutable catalogue inputs and existing bridge infrastructure where safe. Prestarting an empty helper saves only milliseconds. |
| Save immediately as the startup session | Exposes unattended restart to untested state. A separate recovery checkpoint retains the latest work without displacing the last verified startup. It costs extra writes, lifecycle handling and bounded storage. |

## Phased acceptance

1. **Evidence and verifier cost.** Add opt-in monotonic stage timings and rejection diagnostics without logging patch contents. Reproduce the unsuccessful clicks above. Compare offline view probing separately with both instruments and a split-controller effect. Preserve changed-build rejection, descriptor checks, controller restoration, finite render, deadlines and helper crash isolation. Report savings independently of live responsiveness.
2. **Live confirmation and background verification.** Trial supervised live VST3 changes behind an explicit capability gate. Before recovery checkpoints exist, label pending work volatile. For at least 20 changes per instrument report first and warm p50, p95 and failures. Target **under one second p95** from final selection to enabled controls that can change the running instrument. Verify a volume change with worker feedback and audio, record repaint, checkpoint and verified-save timestamps separately. Exercise fast browsing, repeated identical patches, a stale slider release, edits during verification, concurrent unrelated saves and a changed neighbour. Require bounded queue growth, eventual verification of the latest stable edit, no stale replay, unchanged worker and routes, and no new late blocks attributable to verification.
3. **Durable recovery before general use.** Test editor and GUI closure, orderly restart and forced termination before and after each sync, rename and cleanup. Inject full disk, stale base, oversize state, corrupt streams, timeout and verifier crash. Confirm accurate status on reconnect, automatic startup from verified content, explicit recovery of the newest durable candidate and preservation of the previous save. Cover CLAP before enabling its live path. Regress stopped racks, small plugins, LADSPA and LV2. Keep the synchronous fallback for unsupported cases.

### Additional gates for Phases 2 and 3

- While a verifier is slow, failing or timed out, change mute and volume on an unrelated rack. Require prompt worker acknowledgement and audible effect where routed, without a busy refusal. Verify that completing the original job preserves those edits.
- Sustain continuous parameter gestures and rapid browsing on one instrument while a second rack awaits verification. Track queue depth, retained bytes, helper count, CPU and maximum wait per rack. Require bounded resources, fair progress for the stable rack, and eventual verification of the final coherent revision after gestures stop. Exercise A → B → A and edits arriving between verification, publication and cleanup.
- Reorder replies and interrupt each write, sync and rename boundary. No pending record may overwrite a newer edit or become automatic startup state without successful verification and durable commit of the exact current candidate.

The [session and IPC capacity investigation](../roadmap.md#high-priority--session-and-ipc-capacity-investigation) remains a separate prerequisite for wider persistence changes. Budget pending records and IPC independently. Do not duplicate whole banks in normal status frames, raise limits or assume equal controller and component streams. Background verification and recovery storage require separate approval.
