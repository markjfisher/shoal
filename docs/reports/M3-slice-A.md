# M3 Slice A · Offline rack processing

19 December 2026 · **All Slice A automated gates passed. Awaiting owner review.**

[Approved gates](../milestones/M3.md#delivery-and-acceptance) · [Recorded results and impulse trace](M3-slice-A/results.txt) · [Charter](../../PROJECT.md)

The new Rust library compiles and renders a declared rack without a server. The executable, service, UI, IPC and session format are unchanged. No new live audio path is enabled. There are no screens to capture in this slice.

## Acceptance

| Requirement | Test | Result |
| --- | --- | --- |
| R04, R06 mapping and composition | Independent sample oracle, serial and parallel plans, stable addresses, rejection before publication | Pass. 189 matrix streams plus 27 chain streams. No unintended output or shifted impulse. |
| R04, R10 signal and metering | Absolute error ≤ 0.00001, exact silence and clip flags, transitions and failure injection | Pass. 5,755,860 matrix output samples. No block partition differences. |
| R04 handoff and ownership | ≥100,000 blocks and ≥1,000 changes, saturation, stalls, thread-tagged reclamation | Pass. 100,181 calls, 2,004 applied updates, zero render allocations, reallocations or frees. |
| R10 and future R14 control | Typed validation, staging, explicit commit and cancellation, feedback, pressure and safety | Pass. 10,000 adjustments and a separate concurrent run of 2,000 ordered commands. |
| M0–M2 preservation | Locked builds, strict lint and tests, isolated integration and measured direct audio | Pass. No blocked A cases. |

## Signal evidence

[Signal fixtures](../../tests/signals.rs) use the declared IDs and a separate f64 reference with exponential dB conversion. The renderer uses f64 internally and emits planar f32. The oracle combines coefficients independently and compares each output at the same sample index. The matrix run uses 44,100, 48,000 and 96,000 Hz at 1×1, 1×2, 2×1, 2×2, 3×5, 15×15 and 32×8. Each stream repeats at 1, 31, 32, 127, 236, 256, 1,024 and 2,048 frames and the repeating sequence 7/513/1/236/2,048/31. The last block ends at the window boundary.

Each 100 ms input starts with silence through activation. It then carries isolated positive and negative impulses on every channel, DC, seeded noise and a different tone per channel. A second fixture declares a 32-stage alternating +6/−6 dB chain in reverse dependency order and recombines a parallel tap. A deliberate channel swap, 127-frame loss and one-sample offset each failed the comparison as intended.

| Maximum absolute error | Measured | Limit |
| --- | ---: | ---: |
| Output sample | 2.488175 × 10⁻⁸ | 10⁻⁵ |
| Peak | 2.488175 × 10⁻⁸ | 10⁻⁵ |
| RMS | 1.191735 × 10⁻⁹ | 10⁻⁵ |

In the 3×5 trace at frame 514, +1 on input two produced [0, −0.25, −0.1252968, 0, 0] immediately. At 515 the signs reversed. The unmapped fifth output remained zero. Offline algorithmic delay was zero samples. Physical and scheduler latency remain unmeasured.

- The 5 ms linear amplitude ramps span 221, 240 and 480 samples respectively. The first sample advances one step from silence or the last rendered value. The final sample reaches the exact target. Tests include interrupted ramps, zero send, matrix polarity reversal and cross-block completion.
- **Dry bypass skips output trim.** With +6 dB input and +6 dB trim, wet +0.25 becomes about +0.995268. The explicitly mapped second input passes −0.75 unchanged despite its −6 dB gain. Missing dry mapping and settled mute both yield exact zero. Ordinary mute ramps. Safety stop silences the block independently of mute, bypass and queue space.
- Full scale did not latch over-range. A unity sum of two full-scale inputs reached 2.0 and latched it. Subsequent silent windows had zero peak and RMS with hold still at 2.0. The 10 Hz latest-window mailbox counted two unread replacements. Concurrent reads may skip a window during publication.
- NaN and both infinities contributed zero on their input only. The test counted 21 invalid source samples and five invalid output sums separately. A second test forced 256 overflows with a valid dry map. The failing output stayed silent, the independent output passed +0.75 after startup and a muted bypass output stayed silent. No fault selects dry automatically.
- Disconnected inputs supply zeros and reconnect cleanly. Missing or short buffers, invalid block size, rate mismatch, discontinuity and loss of control latch silence. Reuse requires fresh preparation. An error invalidates the whole block. The core clears reachable writable samples within the declared caps. A future adapter must discard the block and silence any excess memory outside those caps. Only planar f32 is representable here.

## Control and real-time audit

[Declarations](../../src/dsp/mod.rs) use caller-supplied nonzero 128-bit identifiers. Input gain and output strips use port IDs. Other stages have independent IDs. A parameter address includes the rack, processor and key, with source ID for a send. Display labels and repeated channel positions do not identify a path. Recompilation resolves IDs again. Live replacement requires the same ordered port IDs, direction and channel metadata. The [compiler](../../src/dsp/compile.rs) rejects duplicate identities and sends, unresolved references, cycles including zero sends, bad metadata and out-of-range values. Gain and ordered sum instructions can form serial and parallel paths. Plugin execution and editing are deferred.

[Control](../../src/dsp/control.rs) exposes metadata, validation, adjust, flush, cancel, commit and status. Adjustment replaces the staged numeric value. The caller chooses a bounded flush cadence. Ordered operations publish a coherent snapshot including earlier adjustments, while committing only the addressed value. Cancel explicitly restores its baseline. A pending transient prevents whole-plan replacement. Feedback reports desired and committed values, the applied target by address, and the applied sequence. Status distinguishes published, applied, settled, ramping and faulted states. A target can be applied before the ramp finishes.

The committed baseline lives in memory only. C must validate and persist before acknowledging durable changes. No timeout, GUI event or transport closure commits anything. The [R14 requirement](../../PROJECT.md#3-product-requirements) defers OSC, MIDI mapping and possible AES70/OCP. Future adapters require an authorized, rate-limited control boundary. No network or RT access was added.

| Bound | Enforced or observed result |
| --- | --- |
| Declaration | 1–64 ports per direction, 128 stages, 1,024 total sends, 128 UTF-8 bytes per label or supplied channel string. Counts checked before compilation. |
| Work per sample per plan | Up to 64 input gains, 128 stages, 1,024 taps, 64 output strips, 1,408 parameter ramps and 192 scalar scratch slots. At most two plans during a fade. |
| Block | 1–2,048 frames. Fixed 64-sample raw scratch and 128 meter lanes. Borrowed input and output audio. |
| Commands | Four queued updates, two retirement slots, at most one adoption per block. History retains applied targets and at most four queued snapshots plus one in flight. |
| Maximum fixture | All structural limits together, 96 kHz, 2,048 frames, both rings full. Retained Rust heap 1,303,568 bytes against a 2 MiB fixture budget. Inline renderer 3,456 bytes and control 288 bytes on x86-64. |

Allow 2 MiB × rack count for this retained-heap test budget. This excludes caller declarations, audio buffers, compilation peaks, allocator overhead, thread stacks and worker infrastructure. It is neither a process RSS ceiling nor a CPU admission limit. Aggregate worker measurements and admission decisions require B.

[Renderer](../../src/dsp/render.rs) checks inputs, inspects the queue, advances preallocated ramps and slots, mixes in declaration order, writes samples and updates the [meter](../../src/dsp/meter.rs). All loops have structural bounds. The callback uses scalar arithmetic, atomics and non-waiting ring operations. No retries, locks, sleeps, I/O, logging, allocation, dB conversion, final reference drops or calls into client code occur on this path. Meter readers use a single version check around atomic data. Control-side compilation, snapshot creation, collection and teardown may allocate or free. The library forbids unsafe Rust in its own code.

- The audio side checks retirement space before adoption. Parameter storage returns immediately after targets are copied. During a plan fade the old engine occupies the reserved capacity until its final sample. Further adoption waits for a later block without stalling rendering. A failed return retains ownership and latches stop. The stopped renderer must return to the control owner for destruction.
- [Pressure tests](../../tests/control.rs) staged 10,000 updates with rendering stopped. 9,999 coalesced. A full queue refused flush and a discrete commit without changing the baseline. After draining, targets arrived in order. A concurrent control/render test checked monotonic feedback and meter consistency through 2,000 commits.
- [Allocator audit](../../tests/realtime.rs) measured each call in a single-test process, separating control work. The 100,181 calls included 1,000 matrix changes, 1,000 mute commands, four further replacements, paused reclamation and a safety stop with both rings full. There were 118 deferred blocks in the pressure phase. Output sentinels were overwritten. Whole lifecycle allocations and frees matched at 18,163 each and 2,654,029 bytes each. Two additional maximum-size calls also had zero allocator activity.
- A thread-local destruction counter observed zero program drops on rendering threads, zero collectible plans at fade sample 239, one control-thread drop after sample 240 and a second at shutdown. Rust allocator counters and source review cannot prove OS scheduling, page residency or future FFI behaviour.

Pinned [rtrb 0.4.1](https://crates.io/crates/rtrb/0.4.1) supplies the two SPSC rings under MIT or Apache-2.0. Test-only [stats_alloc 0.1.10](https://docs.rs/stats_alloc/0.1.10/stats_alloc/) instruments the system allocator under MIT. Both are recorded in the lockfile.

## Reproduction and regressions

On Arch x86-64, Ryzen 9 7900X, Rust 1.98.1 and PipeWire 1.6.12, run the following from the project root for the 14 offline tests. No running PipeWire server or desktop is needed. The existing package still requires its [build dependencies](../walkthroughs.md#build-and-test).

```sh
cargo test --locked --release --lib --test control --test signals --test realtime -- --nocapture --test-threads=1
```

Ran the [M2 regression command sequence](M2-slice-D.md#regression-and-reproduction) with private fixtures, including locked builds, formatting, strict all-target Clippy and Cargo tests. Parallel fixture drivers used a copy of the debug GUI/service QA binary. Existing executable fixtures ran separately during library development. Final Rust runs covered the completed library. The [evidence](M3-slice-A/results.txt) contains release output and selected regression lines, with long lines shortened.

- Core, GUI, service and all features passed 24, 47, 44 and 47 tests respectively, including the 14 new cases each. Release GUI build passed.
- M0 observed one Device, 22 Nodes, 87 Ports and 16 Links. Inventory, observation, temporary patch tests and 87 distinct port hits passed. Baseline and dense interaction p50/p95/max were 27.29/31.87/42.75 ms and 30.52/34.76/40.01 ms with zero idle frames in five seconds.
- Canvas, sessions, document workflows, service and all ten attached scenarios passed, including rollback, durable divergence, interruption, external ownership and recovery. The fixture reported optional SPA parameter warnings and six policy warnings. Expected absent, silent and terminated server tests produced their intended errors.
- Existing direct audio at 48 kHz/1,024 frames passed both control and GUI churn. Each captured 2,818 blocks and 2,885,632 samples with zero signal errors or xruns over 60.118 and 60.117 seconds respectively. This measures M2 continuity only.

## Changes and stop

- `4fae9cfd` records approval, R14 and B measurements in PROJECT.md, README.md and the M2/M3 specifications.
- `2dcf6f2f` adds Cargo dependencies, src/lib.rs and the five src/dsp modules.
- `e0231cf2` adds tests/dsp/mod.rs, tests/control.rs, tests/realtime.rs and tests/signals.rs.
- This report, its results file and status links complete the evidence.

**Stop before Slice B.** After review, the next proposed work is the private native-filter and worker experiment. Process separation does not establish scheduling isolation. Retain the 48 kHz/1,024 and /256 gates, explore /128 and /64 where supported, and stop for review with measured consequences if killing or stalling a worker disrupts unrelated racks. No B implementation, protocol, plugin hosting, persistence migration or deferred UI work has begun.
