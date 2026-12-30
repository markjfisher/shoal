# Session and IPC capacity

30 December 2026 · Investigation for review · [Roadmap](../roadmap.md) · [Accepted patch recovery](../delivered/013-native-patch-sync.md)

**Updated target.** The [studio workload study](studio-capacity.md) supersedes the two-instance trial below.

**Follow-up.** [Surge XT restoration resolved for new captures](surge-restore.md). The original failure measurements below describe the pre-fix build. Discovery already uses at least 81% of its budget, an immediate concern for additional Arturia installs. Capacity and default changes remain separate.

**Original recommendation.** Investigate Surge XT sound restoration first. For capacity, target two independent Pigments racks or several saved patches on one instrument using the existing JSON format. Trial a **3 MiB aggregate** with actual message preflight for the first acceptance target below. Keep the other limits initially. No code, format, installation or default changes in this review.

## Default review

Keep `SHOAL_LIVE_PATCH=1` opt-in for now. Pigments passed owner acceptance. Surge XT meets the same eligibility check and can pass fresh-instance verification while returning a different sound after restart. Synchronous verification reproduced the same issue. Switching off live confirmation alone will not fix it.

After the sound regression passes, enable live confirmation by default for the existing [eligible worker](../../src/ladspa/native/live.rs) only. The service should resolve the setting once, pass explicit permission to each supervised worker and retain `SHOAL_LIVE_PATCH=0` for opt-out. Keep stopped racks, multiple processors, missing or ambiguous ownership, unsupported editors and other formats synchronous. A failed capture must stay guarded. Never retry a stale edit through a different mode.

Show **Live · background verification** or **Synchronous verification** in the Inspector from the first confirmed worker binding, independently of patch activity. Until a worker confirms eligibility show **Checking worker**. Keep recovery visibility independent of the live opt-in so opting out cannot strand an existing checkpoint. In View mode explain that Managed Edit enables recovery and discard. These are proposals. Currently the gate also controls recovery scanning.

## What actually failed

Private PipeWire services, isolated Xvfb and a disposable Wine overlay ran kit `be817d736bbf532f` from `00a2e4c1`. The test used the installed yabridge Pigments VST3 and native Surge XT 1.3.4-7. No owner session writes. Figures below are bytes. Compact JSON measurements use UTF-8 re-encoding without whitespace, so float spelling can differ by a few bytes from Rust. File and canvas lengths are direct measurements.

| Private service operation | Modern instance bytes | Session file | Outcome |
| --- | ---: | ---: | --- |
| Pigments initial capture | 1,176,655 | 1,923,667 | Saved |
| Duplicate that rack | 2,353,310 | Unchanged | Rejected |
| Save first Pigments preset on the original | 1,842,264 | 2,633,494 | Saved |
| Save second preset | ≈2,507,861 | Unchanged | Rejected |
| Pigments and Surge in separate racks | 1,458,768 | 2,444,782 | Both saved |
| Save first Pigments preset in that pair | 2,124,377 | Unchanged | Rejected by 27,225 bytes |

All three failures returned **VST3 and CLAP session data exceeds 2 MiB**. The duplicate request was only 274 bytes and preset requests were about 350 bytes. [Validation](../../src/session/mod.rs) sums the whole compact instance for every VST3 and CLAP, including descriptors, controls, state and user presets. The per-instance count limit of 16 presets was never approached. An initial Pigments modular insert took a 705,424-byte request before native state was captured.

The first preset left a 1,923,667-byte previous save. Rejected subsequent attempts preserved both files. The mixed session retained its 1,926,597-byte previous save. [Portable export](../../src/session/store.rs) uses the same pretty session encoder as save, so expect the same byte count for the same document. Export is independent of the checkpoint and discovery cache. A verified save needs room for the temporary file alongside the session and previous save.

The read-only desktop sample had one Pigments instance with one preset, charging 1,771,327 bytes in a 2,632,567-byte file. Its backup was 2,632,578 bytes. Adding the measured initial Surge would leave 43,712 bytes of aggregate headroom. Patch choice alone can change admission.

## Independent limits

| Boundary | Current limit and observation |
| --- | --- |
| [Discovery](../../src/service/manager/studio/discovery.rs) | 256 libraries and 1 MiB of probe results plus paths. The desktop cache held 66 entries in 854,886 bytes. Compact results alone were 850,190 bytes. Another descriptor the size of Pigments would exhaust the catalogue even before paths. Scan stops with **Catalog budget exhausted**. Reusing an installed build does not require another scan entry. |
| [Session](../../src/session/mod.rs) | 2 MiB aggregate modern instances, 8 MiB pretty JSON document. Other formats and layout still consume document space. Backups and exports are separate files. |
| [Service](../../src/service/manager.rs) | 4 MiB framed JSON. Preflight reserves 8 KiB plus 1 KiB per rack. Pigments status/canvas measured 868,528 / 2,101,110 bytes. Surge alone measured 349,634 / 675,591 with a smaller catalogue. The mixed pair measured 872,393 / 2,391,610, including an 854,415-byte catalogue. Status figures are re-encoded. Canvas lengths include newline. |
| [Editor](../../src/gui/mixer/studio/native_editor.rs) | 2 MiB + 4,096 bytes. Initial payloads were about 1,176,661 and 282,119 bytes. Editor and precision entry omit user presets. Native patch notifications have their own controls and state size check even in live mode. Unix datagram send capacity also depends on the host. |
| [Worker](../../src/plugins.rs) and [helper](../../src/service/manager/studio/runner.rs) | 4 MiB per diagnostic frame and preparation job. Reconstructed one-rack requests measured 1,178,463 and 283,908 bytes using the two saved plans, paths, generation 1 and no samples. Separate racks send separate jobs. A changed plan currently carries complete processors including presets. Offline render feedback has a separate 256 KiB guard. |
| [Recovery](../../src/service/manager/muted/diagnostic/patch/recovery.rs) | 8 MiB private file across racks. A checkpoint carries a snapshot and binding evidence, without the catalogue or preset library. The independent live queue and one in-flight verifier stay bounded. |

The canvas includes the verified document as well as discovery metadata. Conversion through JSON values can lengthen floats. Adding compact instance sizes to a measured canvas gives an estimate only. Preserve **Proposed canvas exceeds IPC frame budget** before publication. For example, two initial Pigments instances would put a similar canvas near 3.3 MB, while three would reach roughly 4.5 MB. These projections use the measured single-rack canvas plus the extra instance payloads, before extra graph metadata. A later oversized snapshot can yield **Snapshot exceeds IPC frame limit** and leave clients without a usable graph.

## Where the space goes

Six successive Pigments changes plus the initial capture gave compact instances of 1,143,534–1,180,029 bytes. The descriptor was 510,990 bytes and controls about 45 kB. Each raw component was 146,910–155,997 bytes. In all seven captures, and in the current desktop bank and its preset, the controller was byte-identical to the component. These are observations on one installed build. Cross-version equality is unproven.

Surge’s descriptor was 159,915 bytes, controls about 18 kB and only component state was present. Nine successful changes and the initial state ranged from 52,002 to 64,929 raw bytes. A separate default capture of ZamCompX2 gave a 136-byte component and no controller, about 4,543 bytes for a modular instance. ZamComp and Surge XT Effects measured about 3,915 and 6,875 bytes respectively. These small effects do not drive the immediate problem.

| Model using initial captures | Today | Share repeated descriptors | Also use binary streams | Also share equal streams within each snapshot |
| --- | ---: | ---: | ---: | ---: |
| Two Pigments | 2,353,310 | 1,842,320 | 1,221,652 | 911,318 |
| Pigments + two presets | 2,507,873 | 2,507,873 | 1,576,871 | 1,111,370 |
| Two Pigments + Surge + two ZamCompX2 | 2,644,509 | 2,129,622 | 1,456,680 | 1,146,346 |
| Same with one preset per Pigments | 3,975,727 | 3,460,840 | 2,167,230 | 1,546,562 |
| Four Pigments + two Surge + four ZamCompX2 | 5,289,018 | 3,584,442 | 2,238,558 | 1,617,890 |

These are payload estimates before references, framing and indexes. Each preset uses the first measured increment of 665,609 bytes. Subtract one descriptor per repeated exact build and signature, then one byte per raw stream byte for replacing hex, then one raw stream only for exact equality. Two different Pigments builds would save **zero** descriptor bytes even at identical sizes. A distinct controller of equal length saves zero stream bytes. An absent controller costs no stream and must stay absent.

Descriptor sharing alone misses the mixed target and cannot help multiple presets. For the initial Pigments state, 620,668 hex characters represent 310,334 raw bytes. Base64 would take 413,784 characters when encoded separately. A single shared hex payload would take 310,334 characters. Neither representation is required for the first step. If later warranted, keep both logical stream roles, validate length and digest, compare actual bytes before sharing, and preserve component restore, controller synchronisation and independent controller restore. Any portable file must contain every referenced payload.

## Surge XT restore evidence

The third forward patch from **Init Saw** in Templates reproduced **VST3 component state exceeds 384 KiB** in Shoal. A separate disposable VST3 measurement program used a bounded memory stream outside the service. The first five component sizes were 52,002, 52,198, 52,086, **446,100** and 52,068 bytes. The fourth value exceeds 393,216 by 52,884 bytes. The controller supplied no separate stream. A 512 KiB ceiling would admit this example by size alone.

In a fresh process the component consumed all 446,100 bytes and returned success. Immediate recapture was 446,099 bytes, dropping to 52,121 after activation and 52,115 after processing. Editable controller values agreed within 0.000001, and audio was non-silent, yet the sound changed. Repeating with the smaller 52,086-byte state also changed the sound. This isolates a restore question independent of the stream ceiling. The exact cause within host or plugin remains open.

**Cross-check with the unmodified kit.** In a new private service for each row, play repeated identical MIDI notes, select the patch, wait for verified save, close the editor, measure the rack output, restart the service and reconnect the test receiver. Compare median second and third harmonic amplitudes relative to the fundamental over ten 4,096-sample Hann windows at 48 kHz. Only the separate measurement program could load the oversized stream.

| Selection | Before restart H2 / H3 | After restart H2 / H3 |
| --- | --- | --- |
| Init Saw, unchanged | 0.502 / 0.335 | 0.502 / 0.335 |
| One forward, live | 0.000 / 0.000 | 0.502 / 0.335 |
| Two forward, live | 0.000 / 0.335 | 0.502 / 0.335 |
| Two forward, synchronous | 0.000 / 0.335 | 0.502 / 0.335 |

The last three returned to the initial saw-like spectrum. The verifier establishes successful API calls and rendering, which cannot by themselves establish sound fidelity. Do not generalise harmonic matching to arbitrary effects or evolving patches. Keep this as a deterministic regression fixture.

## Proposed sequence and acceptance

1. **Restore investigation.** Compare component-only restore with full-bank replay before and after activation, track controller synchronisation and deferred plugin work through the first blocks, and check whether reopening the editor changes the result. Reproduce with a second host if available. Require the small patches to retain their distinct spectra through synchronous, live, recovery and cold restart paths. Retain the 384 KiB guard until the large patch also passes an isolated fidelity check. Then assess 512 KiB per stream with combined message preflight. Two 512 KiB streams in hex leave only 4,096 bytes for everything else in an editor message.
2. **Bounded capacity proposal.** Decouple session accounting first. Today `EDITOR_BYTES` adds 4,096 to `EFFECT_BYTES` and the live candidate queue allows four times `EFFECT_BYTES`. Raising that constant alone would silently raise the Rust editor and queue budgets and diverge from the C++ host. Trial 3 MiB only for aggregate session accounting. Retain 4 MiB IPC, the 8 MiB document and current discovery and recovery budgets. Measure the actual encoded draft, editor initialisation, per-rack jobs and canvas including reserves. Check cold open, import, catalogue refresh, session switch, duplication and native promotion. Reserve for catalogue growth or refuse additional discovery entries with a reason before an existing session loses its canvas. Report required and available bytes at the failing boundary. Never silently drop controls, streams or presets.
3. **Acceptance target.** Demonstrate two independent Pigments racks plus Surge and two small effects, and separately one Pigments with at least two saved presets. Check simultaneous changes, unrelated mutes, service restart, previous-save restore, standalone export/import and recovery while keeping the one-second live editing target. Test exactly at and just beyond each guard. Rejections must leave the verified session and backup usable. Older binaries will reject documents above 2 MiB even with unchanged JSON. Preserve a pre-upgrade copy and explain downgrade limits before the first larger save.
4. **Only if demonstrated demand exceeds that target**, measure a compact canvas and omit unused preset libraries from worker jobs before raising shared frame sizes. Then compare exact-build descriptor references and shared payloads using a versioned self-contained representation, dual reads and explicit upgrade. Bound expanded bytes as well as stored bytes. Exercise unequal, absent and changed-version streams, missing references, tampering and rollback. The 3,975,727-byte model already exceeds today's canvas allowance once the measured catalogue is included. It is outside the proposed first step.
