# 016 · Session capacity

31 December 2026 · R05, R08, R12 · [Capacity design](../design/studio-capacity.md) · [IPC delivery](015-studio-ipc.md) · [Roadmap](../roadmap.md)

**Stage 3 ready for desktop acceptance.** Use matching GUI and service binaries. Before saving beyond the old limits, keep a separate export that your previous build can read. Normal previous-save rotation will eventually replace any small backup.

| Budget | Previous | Stage 3 |
| --- | ---: | ---: |
| VST3 and CLAP instances including descriptors, controls, streams and presets, compact JSON total | 2 MiB | 64 MiB |
| Session file, including whitespace | 8 MiB | 80 MiB |
| Each raw native state stream in Rust and C++ | 384 KiB | 512 KiB |
| Each IPC frame including newline | 4 MiB | 4 MiB |

Session files remain self-contained JSON with hex state and the same schema. Writers use compact JSON when the compact document exceeds 1 MiB. Older pretty documents still load. Session reads, service digest checks and switching use the document budget. Auxiliary reads, rack templates, parameter preferences and pending checkpoints retain their 8 MiB ceiling. The verification queue remains 8 MiB plus one active candidate. Combined editor messages still have 2 MiB plus 4,096 bytes. Two maximum-sized hex streams may leave too little space for controls. Worker preparation and routine canvas limits still apply independently.

## GUI reconstruction and undo

The subscriber charges the compact payload of each referenced part against the 80 MiB session budget, counting repeated uses before cloning. Wire wrappers do not consume document space. The service uses the committed view's content keys to locate requested parts without hashing earlier pages again. The GUI checks content hashes and validates the complete session. Identical views on that connection reuse the validated session, so meter updates avoid copying or revalidating preset banks.

Undo after removing a processor can reinsert more than 4 MiB of state and presets. Large modular edits now use one connection with a declared byte count and bounded JSON chunks. Only one upload can proceed at once. An incomplete transfer cannot enqueue a partial edit. Normal edit permission, ticket, identity, revision and processing checks still apply.

## Isolated measurements

Release builds, private PipeWire and Xvfb, disposable Wine overlay. The [Stage 2 model](015-studio-ipc.md) was rebuilt with valid graph wiring, distinct processors and the recovered 446,100-byte Surge XT Wavetable component. It included four Pigments and two Surge XT racks, ten Zam VST3 effects and ten presets per instrument. Other streams included synthetic sizing data. This exercises management capacity only. No six-instrument audio qualification is implied.

| Operation | Observation |
| --- | ---: |
| Six-rack input / export after duplicating one rack | 34,624,255 / 42,291,139 bytes |
| Create / load and validate | 108 ms / 89–102 ms |
| Project a new revision | 29–30 ms |
| Cold reconstruction / fresh subscription | 132 / 108 ms |
| Initial detail transfer | 5 replies, 17,209,767 bytes |
| Changed scalar revision, cached parts | 57–60 ms, zero detail bytes |
| Identical view reuse, 20-call means | 0.45–0.58 ms |
| Four saved scalar edits through the session writer | 186–210 ms |
| Export / import after duplication | 105 / 217 ms |
| Measurement process peak RSS including comparison copies | 370,544 KiB |

The reconstruction harness included JSON reply framing and parsing in process. Each edit checked the prior revision, and the imported copy had a new identity with identical chains. A separate GUI driver attached to the private service, compared the reconstructed document with disk and exercised the rack view.

Four Pigments workers rejected synthetic current streams and entered quarantine while the GUI still reconstructed the document. For the live comparison, the fixture used real active programs on every instrument and unique port identities. The ten preset entries per instrument remained sizing data. All six workers bound and acknowledged their initial jobs. They stayed bound across three saved control changes. The packaged service and release GUI driver measured the following.

| Six-rack service check | Result |
| --- | ---: |
| Initial GUI attachment / reconnect after edits | 224 / 269 ms |
| Three saved Pigments commands including preview | 419 / 451 / 408 ms |
| Service / GUI peak RSS | 218,128 / 267,672 KiB |
| Rack view frame work, initial median / p95 | 0.103 / 0.146 ms |

Attachment runs from application connection through first received state. Frame timings cover 121 egui driver iterations with the rack view open, excluding sleep, compositor and GPU. RSS excludes worker and Wine processes. These short runs do not establish sustained performance.

### Installed plugins

- Captured two different native Pigments programs. Ran both instances in separate racks with ten preset entries each alternating those two captures. A third rack hosted Jun-6 V, Chorus JUN-6 and Rev PLATE-140. All three workers acknowledged processing requests.
- Five saved scalar commands including preview took 176–202 ms. Saving a preset took 180 ms. Applying a preset took 5.45 s including fresh preparation. Removing Pigments and restoring its 8,449,185-byte graph edit preserved the controls and eleven presets. Undo took 5.53 s. GUI attachment took 78 ms initially, 105 ms on reconnect and 90 ms after private service restart. The saved session was unchanged across restart. Peak RSS reached 143,868 KiB for the service and 129,816 KiB for the GUI driver, excluding worker and bridge processes.
- Surge XT reached Wavetable through native patch changes. Measured output RMS was 0.0300 before restart and 0.0298 after cold restart, with a dominant fundamental in both captures. A separate run killed the private service after checkpointing and before verification. Restart retained the verified file. Explicit recovery restored the exact pending controls and state after fresh verification and preserved the previous file. The recovered preset and six-rack document both passed packaged import and export with exact chain equality.

### Regression and remaining qualification

165 production tests passed with ten ignored by default. The isolated effect handover fixture also passed. Coverage includes the exact aggregate limit and one byte over, stream and document boundaries, stale and corrupt details, multi-page reconnects, truncated graph uploads, secondary file limits and injected write failure. A simulated full disk at sync left both current and previous saves readable and a subsequent save succeeded. Formatting and production Clippy passed.

Stage 4 should measure synchronous validation, repeated document copies, undo memory, durable writes and unrelated mute/volume acknowledgements under contention. Saved parameter requests already exceed 100 ms in the mixed workload. These samples include preview and persistence and do not measure live-patch latency or unrelated-control p95. Keep the existing live-patch gate. Compression and format changes remain deferred.

## Desktop review

1. Export a compatible copy. Open an existing session and check its routes, pins and presets.
2. In a test copy, load two distinct Pigments patches alongside an Arturia effect. Save and apply presets, duplicate a rack, remove a processor and undo.
3. Reconnect the GUI and restart the service. Compare sound and controls, then export and import a separate copy. Check Surge XT Wavetable if available.
