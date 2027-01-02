# Studio capacity for 512 plugins and six instruments

30 December 2026 · Approved working direction · [Stage 1 measurements](discovery-headroom.md) · [Roadmap](../roadmap.md) · [Original measurements](session-capacity.md) · [Surge fidelity](surge-restore.md)

**Progress.** [Stage 1 accepted](../delivered/014-discovery.md) · [Stage 2 IPC accepted](../delivered/015-studio-ipc.md) · [Stage 3 implementation and measurements](../delivered/016-session-capacity.md). The figures below are the original proposal. Stage 2 fetches missing details on subscription and revision changes so existing editing and undo always receive complete sessions. Stage 3 separates auxiliary file budgets and reuses validated sessions for unchanged canvas views. [Stage 4 measurements and recommendations](studio-responsiveness.md) led to [Stage 4A temporary adjustments](../delivered/023-temporary-adjustments.md), ready for desktop review. The responsiveness and failure gates remain open.

**Discovery first.** Take the full catalogue out of routine service replies before increasing scan limits. Then remove preset libraries from processing requests and make the canvas independent of the saved document. Keep self-contained JSON, hex streams and the existing atomic publication protocol for the first capacity trial. No change to DSP admission or the live-patch default.

The [4d64fdb4 investigation](session-capacity.md) correctly identified the first refusal. Its proposed 3 MiB trial fits two initial Pigments instances. The new workload needs **34,575,947 bytes of modern instances**, over eleven times that proposal. Even without any presets it exceeds 4 MiB. Increasing a shared constant would leave other independent failures.

## Evidence and scope

Used the staged kit from the Surge capture correction, private PipeWire and Xvfb, a disposable Wine overlay and read-only installed bundles. All byte counts are decimal. MiB means 1,048,576 bytes.

- Captured 45 successive verified native Pigments changes in an isolated service. Used the first 44 distinct component payloads for four banks of eleven, one current and ten saved per instance. Components ranged from 145,939 to 159,437 bytes. **43 of 44** controller streams matched their component exactly. One pair of 147,097-byte streams differed at two bytes. Keep both logical roles and restore order.
- Used 22 Surge XT captures (17 distinct state payloads, including repeated factory selections) for two more banks of eleven. The isolated host probe used a private larger buffer for the 446,100-byte current component. It recorded the corresponding controller values. Production still rejects that stream. Included ten different Zam VST3 effects with captured default state and default controls, 33,560 bytes altogether.
- Constructed a sizing model from an actual private session, worker request fields and a GUI frame. Cloned six rack envelopes, distributed effects 2/2/2/2/2/0 and supplied distinct processor identities. Reused template routing, projection and worker metadata for sizing. No claim of a valid connected graph, simultaneous DSP or successful oversized production transactions. Actual graph wiring, active meters, extra live banks, float formatting, escaping and reserves will vary. Validate the final workloads with real readers and writers before release.
- Benchmarks ran locally. JSON uses UTF-8 without ASCII escaping. Compact uses no optional whitespace. Pretty uses two spaces. Re-encoded sizes are models. Timings are medians, excluding plugin execution. No user patch data or private session files are included here.

## 1. Discovery is the immediate constraint

[Discovery](../../src/service/manager/studio/discovery.rs) counts libraries before probing, then charges compact probe results plus the path for each descriptor or failure. One library can contribute up to 64 descriptors. The 256-library ceiling bounds probe work. Apply the new count consistently to candidate collection and the final scan loop. The 1 MiB budget also protects replies because catalogue entries currently travel with status and canvas. The desktop cache had 66 keys, 67 descriptors and **850,190 bytes before paths (81.1%)**. A further Pigments-sized descriptor exceeds the remaining 198,386 bytes. Scan order then determines which later entries disappear.

Starting with 63 entries in a real private canvas, repeated the installed small-plugin mix with distinct identities, hashes and paths. Extra large entries clone Pigments metadata as a size proxy. Actual Arturia products may differ. Index rows include path, format, maker, name, label, UID and fingerprint. These are encoded payload measurements, not 512 installed products. The canvas column holds the original single-instrument document constant.

| Entries | Extra large | Full catalogue | Index only | Full canvas including newline |
|---:|---:|---:|---:|---:|
| 63 | 0 | 854,415 | 14,293 | 2,090,026 |
| 64 | 1 | 1,373,138 | 14,526 | 2,608,749 |
| 512 | 0 | 2,109,970 | 114,708 | 3,345,581 |
| 512 | 8 | 6,240,496 | 114,854 | 7,476,107 |
| 512 | 16 | 10,376,437 | 115,014 | 11,612,048 |
| 1,024 | 16 | 11,855,873 | 229,799 | 13,091,484 |

**First delivery.** Publish a catalogue generation, counts and bounded diagnostic summary on status/canvas. Fetch the index when opening the browser or changing generation. Page by encoded size (256 KiB target) and fetch a full descriptor only when needed. Bind requests to service instance, generation, format, class/label and build fingerprint. Preserve ambiguity handling, trusted paths, quarantine and runtime revalidation. Retain the previous usable index during a scan. An incomplete scan must identify count or byte exhaustion and skipped entries, without losing resolution of existing session plugins.

Trial **1,024 candidate libraries, 2,048 descriptors and 16 MiB** of charged results including paths. This covers the measured 1,024 case with about 4.7 MiB spare. It cannot promise 512 very large instruments. Give the derived cache its own bounded reader and writer (20 MiB including keys and errors). The current shared 8 MiB reader would silently turn an oversized cache into a cold scan. Bound enumeration, retained diagnostics, old plus new catalogue memory and GUI descriptor caching. Keep serial probes, per-probe validation, timeouts and failure caching. Preserve existing cache reuse. Never infer trust from a catalogue reference.

## 2. What goes over the wire

The [session validator](../../src/session/mod.rs) explicitly reserves room for the catalogue and graph by capping all compact modern instances at 2 MiB. The [manager](../../src/service/manager.rs) builds full status and adds the verified document to canvas. The [GUI](../../src/gui/managed.rs) decodes and validates that document on receipt. [IPC](../../src/service/ipc.rs) bounds partial reads and queued work with 4 MiB frames, 12 clients and eight queued requests. A slow consumer can lose its subscription. Compression alone would leave the full decode, validation, cloning and queue pressure.

| Cumulative change to the six-rack canvas, 512 entries with eight extra large | Bytes incl. newline |
|---|---:|
| Full | 40,911,701 |
| Catalogue generation only | 34,671,223 |
| Preset names only | 6,137,257 |
| Stream sizes only | 2,741,414 |
| Exact descriptor references | 316,532 |
| Dynamic fields only, document omitted | 84,270 |

The last row is a comparison point. Start with a complete, lightweight view per update, avoiding a delta protocol. Keep graph, identities, current controls, state sizes, preset names and saved/pending revisions. Cache exact descriptors once per connection, including those needed by missing plugins from the verified session. Fetch a selected preset comparison on demand. The service retains all state. Use a dedicated view type with structural validation. A partial view must never be accepted as a session or used to overwrite omitted fields. Reconnect with a fresh generation. Refuse mismatched versions clearly before editing. Preserve full validation at service publication, restore and import.

Nine-run release Rust serde_json Value microbenchmark in ms, excluding construction of the original value, typed validation and teardown. Local Unix stream pair transfer includes receipt acknowledgement, excludes codecs and bypasses production frame guards.

| Payload | Encode | Parse | Clone | Transfer |
|---|---:|---:|---:|---:|
| Full catalogue, 512 including eight extra large proxies | 6.84 | 21.37 | 8.97 | 0.644 |
| Index | 0.065 | 0.252 | 0.092 | 0.018 |
| Full canvas | 39.30 | 48.98 | 18.85 | 5.155 |
| Canvas with references | 0.58 | 1.76 | 0.28 | 0.032 |
| Dynamic only | 0.09 | 0.38 | 0.12 | 0.012 |

**Keep 4 MiB frames.** Exclude preset payloads at the worker/helper boundary after service validation. Reconstruct jobs using current controls, complete native state, descriptor, paths, plan, network and generation. Keep worker identity and verification checks. Treat library-only changes separately from DSP changes. A full processor can remain self-contained for one-off preparation.

| Reconstructed operation | Today | Without preset payloads |
|---|---:|---:|
| Four Pigments jobs, range | 7,513,050–7,715,942 | 1,162,773–1,181,659 |
| Large Surge job | 2,358,148 | 1,080,075 |
| Other Surge job | 1,813,818 | 294,496 |
| GUI modular edit, first Pigments rack, escaped argument | 7,849,661 | 1,266,276 |
| GUI modular edit, large Surge rack | 2,400,740 | 1,107,005 |

GUI save-preset request measured 348 bytes in the model. Native state updates were 659,128 and 912,701 bytes. Editor initialisation already omits presets, peaking at 1,172,651 bytes. Use ID and expected revision for existing processor edits, retaining full data server-side. Never interpret omitted presets as deletion. Keep one-off checked descriptor transfer for insertion. Preflight each actual job, reply and escaped command, including the existing 8 KiB plus 1 KiB per rack canvas reserve. The target assumes six independent racks. A single unusually dense rack can still exceed a job limit and must fail with a specific size diagnostic before publication.

## 3. Storage and codecs

The model contains **28,534,722 bytes of preset maps** (82.5% of compact storage). Current controls and state alone across six instruments total 3,609,244 bytes before checkpoint binding metadata. Scaling every Surge stream to 446,100 bytes by length gives 50,788,535 compact session bytes. This latter figure is an extrapolation.

Five-run medians for Python compression.zstd level 3 on complete pre-encoded buffers, including output allocation. Verified lossless decompression. Times cover compression and decompression only. Encoding variants are sizing experiments. MessagePack uses the same named fields and raw byte streams. The sharing variants retain hex and use an explicit equal-stream reference, then a self-contained descriptor table keyed by exact descriptor digest.

| Representation | Bytes | Zstd bytes | Compress ms | Expand ms |
|---|---:|---:|---:|---:|
| Pretty JSON, hex | 40,132,422 | 837,143 | 12.77 | 26.92 |
| Compact JSON, hex | 34,586,941 | 711,609 | 10.83 | 22.14 |
| Compact JSON, Base64 | 24,669,005 | 942,837 | 10.74 | 19.63 |
| MessagePack, raw streams | 19,313,571 | 507,384 | 6.90 | 3.37 |
| Compact JSON, share equal streams | 21,715,445 | 654,881 | 8.58 | 4.50 |
| Also share repeated descriptors | 19,999,707 | 593,196 | 7.91 | 4.02 |
| Compact hex with synthetic high-entropy stream contents | 34,586,941 | 16,013,348 | 140.01 | 32.10 |

Small differences between compressed variants depend heavily on repeated data and the compressor window. Synthetic entropy is a size stress test only. Never admit by compressed size. Base64 saves 29% uncompressed here, but requires new stream handling and digest semantics because bytes-v1 hashes the hex text. MessagePack saves 44% raw yet only another 204,225 compressed bytes compared with compressed compact JSON. Neither warrants a second persistent representation now. Never discard a controller because its length matches. The [Surge correction](surge-restore.md) also depends on distinguishing an absent controller from a saved one.

In seven private Btrfs publications following the existing temporary write, fsync, previous hard link, rename and directory sync sequence, median cost was **12.62 ms compact** versus **2.15 ms precompressed**. Compression consumed the saving on this machine. Rust Value compact JSON encoding alone measured 30.37 ms and parsing 27.57 ms. These are separate costs, excluding full session validation, graph compilation, hashes and service coordination. Zstd is attractive for optional portable archives or disk pressure, with bounded decoded size and window. Keep Zstandard-compressed JSON as a future session storage option. The reduction in disk space is worthwhile even without faster writes. Defer codec changes until the management capacity work has been assessed.

**Trial 64 MiB aggregate modern data and 80 MiB session document**, compact JSON for large documents with the existing schema and self-contained exports. The all-large estimate fits with about 15.6 MiB aggregate slack. The document allowance covers layout, legacy processors and metadata. Retain readable small saves where practical. Preserve old pretty reads, hashes, locks, conflict checks, atomic publication, previous save and explicit pending recovery. Budget up to 240 MiB for two maximum documents plus a new temporary file, plus checkpoints and separate exports. Keep a compatible backup before crossing old reader limits. Earlier builds cannot open larger saves.

## Review sequence and gates

1. **Discovery headroom first**, independently releasable. Separate index and details from status and canvas, then lift discovery and cache limits together. Verify 512 and 1,024 entries, multiple classes per file, eight and sixteen large proxies, cold and warm scans, rescan while browsing, changed binaries, stale responses and exact boundary refusals. Confirm ordinary graph access and existing racks survive a failed scan.
2. **Bound each transfer.** Remove unused preset payloads from jobs and GUI commands. Ship the lightweight canvas before enabling large sessions. Test reconnect, missing plugins, named views, duplicate, compare/apply preset, undo, save, import and export. Keep editor budget 2 MiB + 4,096, queue 8 MiB plus one verifier, recovery 8 MiB and current worker, probe and feedback bounds independent of the new session budget. Split shared constants and file readers first, including preferences, rack library and checkpoints. Retain existing rack and DSP limits.
3. **Surge and storage trial.** Raise the Rust and C++ per-stream checks together to 512 KiB. Enforce combined editor payload bytes separately. Two maximum hex streams already consume 2 MiB before controls or descriptors. Verify the actual 446,100-byte patch through save, preset, export, recovery and cold audio restoration. Keep oversize refusals atomic and actionable. Test the aggregate and document changes on management-only fixtures without requiring all DSP to run.
4. **Responsiveness gate before rollout.** Measure peak RSS, queue occupancy, validation, encode, durable publication and unrelated mute/volume acknowledgement at full load, with rapid browsing, continuous gestures, slow readers and concurrent recovery. Aim for under 100 ms p95 unrelated control acknowledgement on the reference desktop and retain sub-second supported live patch editing. Avoid repeated full serialisation on the coordinator. Reuse validated revision results where safe. If necessary, prepare one immutable revision off-thread with one coalesced successor, rechecking ownership, revision and file identity before atomic commit. Never acknowledge unsaved work as durable or promote an unverified candidate.
5. **Failure and compatibility gate.** Exercise just below, at and above each limit, hostile counts and lengths, low disk, interrupted writes, stale snapshots, damaged recovery data, old sessions, previous-save restoration and portable round trips. Bound decoded collections and total retained bytes as well as encoded bytes. Profile the old and new catalogue together and working, previous and draft sessions before locking in the proposed ceilings. Preserve verified-only startup and reject before disturbing working audio. No automatic migration, external blob store or change of live default in this proposal.
