# Shoal — project charter and development brief

**Status:** M0, M1 and [M2](docs/milestones/M2.md) accepted. [Slice A](docs/reports/M2-slice-A.md) formally accepted. [Slice B](docs/reports/M2-slice-B-refinement.md) functionally accepted with [deferred UI defects](docs/UI-backlog.md). [Slice C](docs/reports/M2-slice-C.md) accepted following owner testing. [Slice D](docs/reports/M2-slice-D.md) accepted after 5/5 owner tasks on Hyprland. [M3 specification](docs/milestones/M3.md) approved. [Slice A](docs/reports/M3-slice-A.md) accepted after owner reproduction of all 14 tests. [Slice B evidence](docs/reports/M3-slice-B.md) confirmed by owner reproduction of the required suite. Worker isolation approved. [Reliability investigation](docs/reports/M3-slice-B-reliability.md) found a separate latency failure. Callback-only containment and generic Filter test results accepted. [Activation investigation](docs/reports/M3-slice-B-activation.md) localized stale delivery to the final filter-to-receiver edge. [PipeWire internals](docs/reports/M3-slice-B-internals.md) confirmed a missed first forwarding pass in one captured start. [Inactive lifecycle tests](docs/reports/M3-slice-B-lifecycle.md) found no guaranteed forwarding barrier. **Slice B is architecturally accepted for continued development. Final live audio correctness acceptance remains outstanding.** Outstanding dependencies include [PipeWire #5667](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5667) and the separate unresolved transient churn anomaly. [Revised Slice C plan](docs/milestones/M3-C.md) approved. [C1 documents and migration](docs/reports/M3-C1.md) accepted after owner reproduction. [C2 manager and CLI](docs/reports/M3-C2.md) accepted. [C3 muted supervision](docs/reports/M3-C3.md) accepted. [C4 private reconciliation](docs/reports/M3-C4.md) accepted for management. Live continuity remains failed. [D1 rack inspection](docs/reports/M3-D1.md) accepted after Hyprland review. [D2 rack configuration](docs/reports/M3-D2.md) functionally accepted. [D3 workspace plan](docs/milestones/M3-D3.md) approved. [D3a rack workspace](docs/reports/M3-D3a.md) accepted. [D3b parameter inspector](docs/reports/M3-D3b.md) accepted. [D3c output maps](docs/reports/M3-D3c.md) and [D4 offline diagnostics](docs/reports/M3-D4.md) functionally accepted on automated evidence. M3 live acceptance and D5 remain open. [M4](docs/reports/M4.md), [M5](docs/reports/M5.md) and [M6](docs/reports/M6.md) functionally accepted, including the full M6 walkthrough on Hyprland. [D5 and replacement sequencing](docs/milestones/M3-D5.md) approved. [D5 implementation](docs/reports/M3-D5.md) partially demonstrated in private fixtures. Live acceptance failed. [Bounded D5 investigation](docs/reports/D5-investigation.md) identifies a private driver switch and corrects lost policy observation history. [Revised native processing](docs/reports/D5-native.md) continued through driver changes. Fan-out continuity failed. [Private microphone investigation](docs/reports/D5-sinks.md) identifies driver-dependent monitor latency and partial restart during quantum reconfiguration. Native playback remains gated.
**Project:** Shoal (`shoal`)  
**Purpose:** A PipeWire-first modular audio patchbay, plugin host and effects rack manager for Linux.  
**Audience:** The project owner and Astra (implementation agent).

### Daily owner use · 22 December 2026

[Current roadmap and R01–R14 review](docs/roadmap.md). Installed Shoal is the owner's daily environment. Prioritise intentional application destination replacement alongside additive routing. Preserve external fan-out, explicit targets and the silent default. Public acceptance remains separate.

### Owner production transition · 22 December 2026

- Bring forward M8 as one installed owner delivery ahead of M7. See the [proposed plan](docs/productionizing/README.md), [desktop evidence](docs/reports/owner-transition-baseline.md) and [UI priorities](docs/UI-backlog.md). The agreed direction supersedes preview-specific restrictions for the next candidate. Implementation details and desktop activation require separate review.
- R03, R08, R12–R13. One production service automatically validates and activates the configured studio on intentional start. Use XDG storage, human-editable TOML and the existing JSON session model. Preserve offline inspection, explicit recovery, emergency shutdown, pauses and external ownership. Login startup remains opt-in.
- R01–R07, R09–R10. Permit supported editing in a running studio. Retire the personal build, fixed routes, preview control limits and separate stage/arm workflow. Inspection and navigation are always available. Remembered default playback excludes declared targets unless the user explicitly includes them. Preserve additive routing and reviewed external removal.
- Keep historical preview and public D5 results intact. Requalify the installed candidate privately before a separately authorised desktop trial, verified rollback and daily-use decision. No cutover, startup change or general release is approved here.

### Routing scope · 21 December 2026

- Apply the [routing responsibility decision](docs/milestones/routing-scope.md). Shoal manages its own edits, saved routing intent and safe processing. It does not classify capture signals or control access by other clients. Independent raw and processed fan-out is normal.
- Distinguish incorrect Shoal edits from independent external links. External changes may disrupt processing only when they demonstrably compromise correct or safe operation. Retain editing, ownership, feedback, output and worker safeguards.

### M3 approval · 19 December 2026

- Approve the [M3 architecture and gates](docs/milestones/M3.md). Per-rack processes do not guarantee scheduling isolation. Stop at B for review if a kill or stall disrupts unrelated racks. Measure 48 kHz at 128 and, where supported, 64 frames as exploratory points.
- Keep parameter identities and validated operations transport-independent. A transient adjustment and a durable commit have distinct meanings regardless of input device. Shoal must never substitute dry audio on failure of a configured wet-only path.

### M2 approval

- Keep selection and Delete independent of link lifetime. Managed deletion must remove both durable intention and live owned link through the same interaction. Safe external disconnection remains deferred R02.

- Selection filters for nodes, connections and removable connections are explicit. Refuse deletion of any ineligible set and confirm multi-link deletion once.
- M2 requires explicit service preview and activation. Eventually support optional unattended restoration of an explicitly authorised session by a systemd user service without the GUI, respecting persisted pauses, unresolved or ambiguous identities and recovery safeguards.
- Commit managed edits durably on change, save layouts and bookmarks explicitly and restore the local camera automatically.

### Owner decisions at M1 acceptance · 18 December 2026

- Preserve the accepted Hyprland interactions and visual treatment. With optional stereo enabled, show the second cable only over a compatible target. Deliberate cross-channel drops remain individual routes.
- In M2, use middle drag for pan and left background drag for marquee selection. Unify selection of nodes and all visible connections, preserve modifier selection and group movement, and provide selection-aware menus, alignment and distribution with layout history.
- Keyboard removal remains subject to patching and ownership checks. Selection grants no authority. Keep layout commands independent of routing.

### Owner decisions after discovery · 17 December 2026

These decisions qualify the original proposals and sequencing below. See [discovery](docs/discovery.md) and [M0](docs/milestones/M0.md).

- PipeWire is authoritative for observed topology. Shoal owns explicitly managed intent. Disconnect inside Shoal removes intent. Temporary endpoint loss retains it for restoration. Unexpected external disconnection pauses reconciliation and reports divergence.
- Preserve the accepted custom egui canvas, smooth node movement, mouse-centred zoom, background pan, global text scaling, node and port highlighting with secondary rings, shaped audio and MIDI pins, wire underpasses, highlighted wires on top and inspector navigation.
- Consider named viewport bookmarks, optional minimap/navigation and persisted camera state alongside M2 layout persistence. These UX requirements are outside M1.
- M1 starts read-only. PipeWire alone confirms topology. Keep pending operations separate. M1 patching uses temporary connection-owned links and disconnects only those created by Shoal. Safe removal of explicitly selected external links remains deferred R02 functionality.
- After explicit enablement, drop to patch without routine dialogs. Fan-in and fan-out preserve existing routes. Exact duplicate drops do nothing. Single ports are fundamental. The optional Stereo toggle starts off and pairs only unambiguous FL and FR metadata. Keep each link independently inspectable and removable.
- Prefer independent PipeWire rack boundaries with compiled internal graphs, subject to testing. JACK and Carla remain fallbacks. Investigate per-rack process isolation before M3. Protect unrelated racks where possible. Failed rack ports may disappear temporarily if recovery is reliable.
- Generic parameters are mandatory. Prefer floating native editors and defer embedding. Preserve typed MIDI visibility now. MIDI routing will be required later, with active MIDI processing deferred.
- Judge replacement by functional chain equivalence. LV2 and LADSPA substitutes are acceptable, including for ZamComp. VST3 remains P1. Revisit LADSPA versus LV2 order at the first hosting milestone using complexity and actual coverage.
- Arch source-first delivery. Prefer permissive licensing and independent libraries. License and long-term dependency choices remain open.

## 1. Mission

Build the audio routing application the owner wants to use every day, not a feature-for-feature rewrite of Carla or Element.

Shoal should combine the advantages of Carla's system-wide patchbay with the advantages of Element's modular, reusable processing graphs. Physical interfaces, virtual devices, applications and hosted processing chains must coexist in one coherent visual environment. The user must not have to open a separate patchbay application just to connect a plugin chain to another PipeWire node.

Prefer a Linux-native, Rust-led design. Treat PipeWire as a first-class platform, not merely a compatibility driver behind a conventional two-channel plugin host. Use mature native libraries where warranted; purity of implementation is less important than correctness, stability, responsiveness and maintainability.

The application is not a DAW. It is a live audio infrastructure tool with an interactive control surface.

## 2. Owner context and known requirements

### 2.1 Environment

- Arch Linux, Omarchy/Hyprland on Wayland, with XWayland available.
- PipeWire and WirePlumber; JACK compatibility is already used successfully with Carla.
- Focusrite Clarett 4Pre USB (Pro Audio profile in the observed graph). More channels exist than are currently used.
- Owner is an experienced developer (C++20, Rust, Kotlin/Java and Linux tooling), comfortable with source builds, diagnostics and explicit configuration. Project should still provide a usable GUI rather than requiring configuration hacks.
- Existing audio setup is production-like: used for microphone processing, work calls, gaming/voice chat, desktop audio and recording. Avoid disrupting it.
- Owner's previous projects (FujiNet-NIO and Botched) favour clear architectural boundaries, small acceptance-tested implementation slices, measurable improvements and explicit stop points rather than speculative large rewrites.

Linux x86-64 is the initial deployment target. Other Linux architectures and distributions are welcome if inexpensive to support; do not make cross-platform support a dependency of the MVP.

### 2.2 Existing audio graph

The owner has an established PipeWire drop-in named `99-custom-sinks.conf`. It creates stereo virtual devices through null-audio adapters. The following names are taken from the existing configuration:

| Description | PipeWire node.name | Media class |
| --- | --- | --- |
| Null Audio | null_sink | Audio/Sink |
| Games Audio | games_sink | Audio/Sink |
| Music Audio | music_sink | Audio/Sink |
| Desktop Audio | desktop_sink | Audio/Sink |
| Chrome Audio | chrome_sink | Audio/Sink |
| Discord Audio | discord_sink | Audio/Sink |
| Slack Audio | slack_sink | Audio/Sink |
| Master Mix | master_sink | Audio/Sink |
| Recorder Sink | recorder_sink | Audio/Sink |
| Microphone Input | mic_sink | Audio/Source/Virtual |
| Discord Microphone | discord_mic_sink | Audio/Source/Virtual |
| Transcribe Source | transcribe_sink | Audio/Source/Virtual |

The configuration also defines an existing PipeWire Master Gain Control filter chain using the LADSPA `amp_stereo` plugin, with `master_gain_input` and `master_gain_output` nodes.

Observed Carla graph examples include Clarett physical capture ports, a Line 4-5 Gain processing chain, a microphone gain/RNNoise chain and stereo virtual microphone destinations. The microphone chain feeds the Microphone Input and Discord Microphone devices. Application sinks have playback ports and monitor outputs; virtual sources have input and capture ports. The precise current routing, complete plugin inventory, all gains and hardware channel mapping must be captured from the owner or a read-only export before any migration is attempted.

External device definitions are not owned by Shoal initially. Discover and use them as they are. Do not recreate, edit, delete, or take exclusive control of existing virtual devices.

### 2.3 Why Element was rejected

Element was evaluated as a potential replacement for Carla. Its useful ideas include horizontal graphs, nested effect graphs and embedded plugin interfaces. The blockers were:

- its internal plugin graph does not directly display the complete system PipeWire graph as individual connectable devices;
- external routing needs another application or external configuration;
- its JACK I/O abstraction constrains channel allocation and may depend on currently connected ports;
- plugin discovery paths were awkward to configure, and LADSPA support in the owner's installation was uncertain.

Shoal must not recreate these architectural or usability problems. No aggregate stereo or multichannel proxy device should be required for the ordinary external routing workflow.

## 3. Product requirements

Use these IDs for acceptance criteria, issue tracking and design changes. Requirements are target behaviour, not a claim that support already exists.

| ID | Requirement | Priority |
| --- | --- | --- |
| R01 | Live system-wide PipeWire graph: discover nodes, ports, links, devices, direction, channel labels and updates. Represent physical hardware, applications, virtual sinks/sources, and Shoal-owned processing nodes together. | P0 |
| R02 | Connect and disconnect individual ports graphically. Support optional stereo pairing, additive fan-in and fan-out, and inspectable connection status. No hidden duplicate or unintended links. | P0 |
| R03 | Save routing intent, node positions and processing configurations; restore and reconcile managed links on restart, device reconnect or application arrival. Never silently remove unrelated links. | P0 |
| R04 | Real-time audio processing: gain, mute, bypass, mixer and meters; support mono and stereo, flexible channel counts and stable channel mapping. Do not tie port identity to the number of currently connected channels. | P0 |
| R05 | LADSPA and LV2 plugin hosting; discovery via standard and user-defined paths, format-aware scan, parameter editing, state/presets where supported, and readable failure diagnostics. | P0 |
| R06 | Processing chains and reusable nested racks: named input/output boundaries, serial/parallel routing, instance state, expand/collapse and drill-down. Racks should appear as useful logical nodes in the same workspace as external devices. | P0 |
| R07 | Plugin GUI support: generic parameter editor at minimum; native floating editors for supported formats and practical embedded editors where feasible. Wayland/XWayland behaviour matters. | P0 generic; P1 native/embedded |
| R08 | A background audio service independent of the GUI lifecycle. Closing/restarting the GUI must not stop ongoing processing. A client should be able to recover state from the service. | P0 |
| R09 | Modern graph UX: horizontal left-to-right audio flow, zoom/pan, drag/reposition, multi-select, undo for supported actions, clear port/connection labels, colour/grouping, search and individual node inspection. Preserve layout. | P0 core; P1 enhancements |
| R10 | Monitoring: signal levels, active/bypassed/error states, sample rate, quantum, xruns, reported latency and diagnostic logs. Keep meters readable and avoid GUI-induced audio glitches. | P0 core; P1 latency tools |
| R11 | VST3 and CLAP hosting. VST2 only if a documented need and acceptable dependency/licensing path are established. | P1 |
| R12 | Robust plugin scanning, failure containment, saved-state recovery and safe handling of unavailable devices/plugins. Provide a dry-run restore and understandable error reporting. | P0 baseline; P1 enhanced isolation |
| R13 | Export/import portable Shoal sessions; assess Carla project import as an optional migration aid. Initial acceptance must not rely on an importer. | P0 native; P2 Carla import |
| R14 | External control surfaces and automation. Evaluate OSC and MIDI mapping, and AES70/OCP where useful. Use typed stable parameter addresses, validated operations, applied-state feedback and explicit authority. Network adapters require separate authentication, permissions and rate limits. Keep raw local IPC and RT threads private. | Deferred beyond M3 |

P0 = required for a usable replacement candidate, delivered incrementally. P1 = next priorities. P2 = optional. Discover which precise plugins are required before finalising P0 format coverage; do not declare replacement readiness if a required plugin cannot be hosted.

### UI principles

- A single workspace for system routing and processing, with optional dedicated rack views and inspector.
- Provide an original interface tailored to this workflow. Study other applications for behaviour and UX lessons without reproducing their exact appearance or assets.
- Keep patching predictable: drag ports, remove links, distinguish audio vs MIDI/control, provide usable hit targets, clear hover/selection feedback and port names.
- Large monitor and dense graphs are real use cases; verify usability on the owner's display and at lower resolutions.
- Show both desired and observed state when a saved connection cannot currently be realised. Missing external devices should not cause the rest of the graph to be discarded.
- Grouping a rack visually must not imply that external connections exist when they do not. Distinguish logical rack wiring from live server links.
- Do not force plugin UI embedding if it is brittle. A reliable floating native editor plus generic controls is preferable to an unstable embedded window.

## 4. Architecture principles (proposed, to validate)

### 4.1 Authority and separation

PipeWire owns observed system topology. Shoal owns its session, processing definitions, layout and explicitly managed routing intent. These are distinct models, reconciled deliberately. Never maintain a second competing copy of the entire live system graph that is assumed to be authoritative.

Conceptual boundaries:

- PipeWire adapter: registry/events, nodes/ports, link operations, stable identity resolution, stream/filter lifecycle.
- Domain/control layer: owned processing graph, desired routes, session model, validation, commands, undo, reconciliation.
- Real-time DSP/host layer: precompiled processing plans, buffers, parameters, format adapters, latency and meters.
- Background service: owns processing lifetime and control state.
- GUI: observes model and issues commands, with no dependency from the audio callback to GUI code.
- CLI/diagnostics: inspect topology, validate sessions and exercise operations independently of the GUI.

These are responsibility boundaries, not instructions to create six crates or processes immediately. Start with the fewest abstractions that prove the interfaces, and split when the need is evidenced.

The preferred end state is a native PipeWire backend with stable externally routable ports on processing nodes/racks and no fixed device-wide channel-count limitation. Investigate a Node per rack/processor versus internal compiled graphs exposed at rack boundaries, including scheduling, cycles, latency, reconnect behaviour and idle/suspend. Evaluate native PipeWire filter APIs versus JACK interoperability as an implementation step. The UI must represent the real topology honestly whichever design wins.

### 4.2 Real-time safety is mandatory

- No allocations, blocking locks, file/network I/O, synchronous logging, GUI calls or unbounded work on a real-time callback path under Shoal's control.
- Allocate and validate processing plans outside RT; publish configuration changes via bounded mechanisms with RT-safe lifecycle/reclamation.
- Handle variable buffer size, negotiated sample formats/rates, discontinuities, bypass, silence on failure, and bounded parameter/meter transport.
- Explicitly validate cycles/feedback and channel mapping. Do not silently create a feedback loop or sum signals onto the wrong destination.
- Separate screen redraw rate from audio processing. Do not stream every audio sample into the GUI.
- Unsafe FFI must be narrow, documented, audited and tested. Plugin code is untrusted native code; Rust cannot guarantee that foreign code is RT-safe or memory-safe.
- Scan/probe plugins outside the live audio-processing process where practical from the first host milestone. Decide whether playback isolation is feasible separately; do not claim crash containment if a plugin fault can terminate the service.

### 4.3 Persistence and routing ownership

- PipeWire runtime object IDs are ephemeral. Persist stable semantic identifiers where available (node.name, port names/channel positions, device identifiers and other validated properties); handle duplicate/ambiguous names without guessing.
- Treat desired connections and observed links separately. Reconciliation must be idempotent, limited to Shoal-managed intent, observable and reversible. Cooperate with WirePlumber and manual patchbay changes; define policies for conflict and user overrides.
- Use a versioned, human-inspectable session format with atomic saves and recoverable previous revisions. Persist per-instance plugin state separately as needed; never silently share it across instances.
- Missing plugins are explicit placeholders with diagnostics; define safe bypass/silence behaviour without automatic dry fallback on wet-only paths.
- No automatic modification of the user's PipeWire/WirePlumber configuration, system default devices, or startup settings without explicit approval.

### 4.4 Technologies — candidates, not commitments

Investigate [pipewire-rs](https://pipewire.pages.freedesktop.org/pipewire-rs/pipewire/), [jack](https://crates.io/crates/jack), native libpipewire/lilv bindings, [effekt](https://docs.rs/effekt/latest/effekt/), and other maintained Rust host libraries as appropriate. Consider egui plus a node-editor library, and alternatives with stronger native plugin editor embedding.

Carla's C API/backend is a candidate for a bounded compatibility experiment, not the default architecture. Compare it with native hosting: maturity, state support, thread model, port exposure, plugin UI, licensing, testability, failure containment and maintenance burden. Prefer reuse over writing plugin-format implementations from scratch when it meets requirements.

References for discovery:
- Carla: https://github.com/falkTX/Carla (GPL-2.0-or-later; verify specific components and dependencies)
- Element: https://github.com/kushview/element
- qpwgraph: https://github.com/rncbc/qpwgraph
- RNNoise plugin used by the owner: https://github.com/werman/noise-suppression-for-voice
- PipeWire documentation: https://docs.pipewire.org/

Verify the current state of candidate projects and licenses. Do not assume they support hosting just because they support authoring plugins. Record dependency and project licensing options before introducing legally or architecturally significant dependencies. Keep the Rust workspace understandable, with a small dependency footprint justified by real needs. License selection is an owner decision.

## 5. Roadmap and milestone exit gates

Follow the [current roadmap](docs/roadmap.md) for owner delivery order. The original milestone gates below remain the historical reference. Each milestone needs its own detailed acceptance document before implementation. Do not generate speculative detailed implementations for all milestones on day one. Record any suggested reordering with its rationale and obtain agreement for material scope changes.

| Milestone | Outcome | Minimum acceptance evidence |
| --- | --- | --- |
| M0 — Discovery and topology | Architecture decision proposal; read-only inventory CLI after approval | Evidence-backed trade-off matrix, owner workflow inventory, isolated read-only topology inspection matching `pw-dump`/`pw-link` on a representative server; no live modifications. |
| M1 — Visual patchbay | Interactive system graph with live updates | Real nodes/ports/links, horizontal flow, safe connect/disconnect, stereo links, layout/navigation; tests with synthetic devices and an owner-approved manual graph test. |
| M2 — Persistent routing | Saved sessions, desired/observed reconciliation and diagnostic CLI | Round-trip persistence; restart, late arrival, disappearance, ambiguous identity, conflicting manual link and idempotency tests; unrelated links unchanged. |
| M3 — Built-in DSP | Audio service with gain, mute, mixer, bypass and meters | Deterministic signal tests, channel independence, stable ports, clipping/feedback checks, timing/xrun measurements and GUI disconnect/reconnect with uninterrupted processing. |
| M4 — LADSPA | First external plugin host | Scan default/custom paths, mono/stereo hosting, controls, state restore and invalid/crashing scan handling. Verify owner-relevant gain and RNNoise plugin fixtures at compatible sample rates. |
| M5 — LV2 | Full useful LV2 support | Bundle discovery and custom paths, correct URIs, port metadata, controls, state/presets and latency; generic UI; native editor feasibility and tested limitations; representative RNNoise chain. |
| M6 — Racks | Reusable nested modular chains | Serial/parallel chain, independent rack instances, stable named input/output boundaries, expand/collapse, save/load/duplicate, top-level routing and no processing loss caused by GUI navigation. |
| M7 — Additional formats | VST3 and CLAP, based on proven dependencies | Representative real plugins, scanning, parameter/state recall, latency, native GUI and failure behaviour. Document exclusions per format. |
| M8 — Daily-driver hardening | Reliable integrated service and GUI, packaging and migration | End-to-end owner-config acceptance, service restart/recovery, hardware reconnect, GUI restart, packaging/install/uninstall, long-running audio tests, rollback to Carla, documented residual limitations. |

M3 is where GUI-independent audio processing becomes real; M8 is hardening, not the first implementation of the service boundary. Consider a minimal service/CLI split earlier if discovery shows it is needed. M5 native editors and M7 formats may be staged independently based on dependencies and owner priorities.

### Replacement acceptance scenario (cross-milestone)

Create an isolated, reproducible fixture mirroring the owner's graph, then validate on the real system only with explicit permission. The fixture need not contain actual microphone audio.

1. Discover the Clarett or a synthetic equivalent and every configured virtual node, including the existing master gain chain.
2. Route three separate hardware inputs and six independent stereo application streams, preserving their identities (15 logical input channels in total, not necessarily one host device). Connect or process each independently, with no unintended crossfeed.
3. Reproduce an input gain chain and microphone gain + RNNoise chain; fan out processed microphone audio to the two virtual microphone destinations. Verify the installed plugin release and Mix/Dry Mix semantics instead of copying values blindly. RNNoise's upstream documentation requires 48 kHz; verify the negotiated rate and latency configuration.
4. Route independent application audio to a master mix or recording destination according to a validated owner routing map. Do not derive the complete wiring from a cropped screenshot.
5. Preserve existing external nodes/defaults; restore routing and processing state after controlled restart, handle a missing endpoint without affecting unrelated links, and recover after its return.
6. Close/reopen the GUI during active audio, verify continuous processing and accurate rediscovered state.
7. Compare Shoal with the existing Carla baseline for latency, CPU, xruns, reliability and ease of use. Record test environment, sample rate, quantum, plugins, run duration and measured results. Do not invent numerical performance targets before measuring a baseline.
8. Demonstrate a safe rollback with the original Carla project and PipeWire configuration intact.

## 6. Engineering and delivery agreement

- Use a Rust/Cargo workspace as appropriate; prefer stable Rust and keep build/run instructions reproducible on Arch. Pin important dependency versions and commit the lockfile for the application. Format/lint/test on each implementation slice.
- Test domain and persistence without a live audio server. Integration tests should use an isolated PipeWire environment or a dedicated opt-in fixture, not the user's production graph. Where isolation is unavailable, report the limitation and request an explicit manual test.
- Use deterministic generated test signals (sine, impulse, silence, separate channel tones); test processing, bypass, disconnect/reconnect, multiple channels, route identity, and state recall. Record audio measurements rather than relying only on screenshots.
- Treat Wayland/XWayland UI integration and third-party plugin lifecycle as explicit acceptance work, not hidden implementation details.
- Establish a repeatable baseline for CPU, memory, processing deadlines, latency and xruns. Distinguish plugin-reported latency from measured end-to-end latency. A failure to meet baseline requires a report and an agreed fix or waiver.
- Keep commits small and focused, document changes and preserve unrelated owner edits. Do not reset, overwrite or clean existing work without permission. No pushes, global package changes, live routing edits, deployment or autostart changes unless requested.
- Each milestone report must include changed files/commits, mapped requirement IDs, executed commands/results, screenshots where useful, measured data, deviations, failure modes, remaining limitations, and a clear next-step proposal. Mark unrun or blocked tests accurately; do not claim success on mock tests alone.
- Stop at milestone boundaries and wait for review. Do not roll forward automatically into the next milestone because tests passed.

## 7. Documentation model

This `PROJECT.md` is the initial source of truth for product scope, priorities, constraints, acceptance philosophy and development authority. Maintain it when the owner approves requirement changes; don't silently rewrite its meaning to fit an implementation.

Suggested structure once discovery is approved:

    PROJECT.md                  # authoritative charter
    README.md                   # short user/build overview
    AGENTS.md                   # concise agent workflow, points here
    docs/
      discovery.md             # evidence, questions, dependency comparison
      architecture.md          # accepted design and boundary contracts
      decisions/                # numbered ADRs and superseded decisions
      milestones/
        M0.md                   # discovery/validation gate
        M1.md                   # detailed spec only when next milestone approved
        ...                     # each next milestone created at the appropriate time
      reports/                  # dated evidence and acceptance results

Avoid duplicated requirements: milestone docs should refer to the Rxx IDs and describe concrete deliverables, tests and exclusions. Record decisions separately; do not create nine verbose milestone documents before M0 discovery.

## 8. Astra — first assignment (do this now)

**Read this charter and perform discovery only. Do not implement the application, scaffold a speculative workspace, install packages globally, change the owner's audio setup, or begin M1.**

1. Inspect the repository, any owner-provided configuration/examples and working-tree state. Confirm whether it is empty; preserve existing files.
2. Analyse relevant existing software and libraries in depth. Compare at least a Rust-native PipeWire-first design, a JACK-backed option, and reusing Carla's host backend behind a Rust control layer. Identify which approach satisfies R01–R13 without fixed device-wide I/O constraints.
3. Identify concrete APIs and experiments needed to prove: topology discovery and mutation, channel allocation, link ownership/reconciliation, RT processing, plugin format hosting, native UI embedding under Hyprland, and service independence. Consider licensing and maintenance risks.
4. Ask the owner for only information that materially changes the architecture: plugin inventory/versions, actual routing export and restoration semantics, whether MIDI is required, whether native editor embedding is essential, security/isolation expectations, and packaging/license preferences. Do not assume the cropped graph is complete. Provide exact read-only diagnostic commands the owner can run when needed (e.g. `pw-dump`, `pw-link -l`, `wpctl status`).
5. Produce `docs/discovery.md` with source links, evidence, recommended architecture and rejected alternatives, open decisions, risks, and a minimal M0 proof plan. Include a provisional ADR or decision proposal if useful. Draft `docs/milestones/M0.md` with bounded, measurable acceptance criteria and explicit environment assumptions. Do not create other detailed milestone docs yet.
6. Present the recommendation and questions in a concise report. **Stop and await owner approval before any implementation or live experiments beyond read-only investigation.**

The objective is not to maximise lines of code produced. It is to establish confidence that Shoal can become a reliable daily-driver audio application on the owner's system without reproducing the mistakes identified in existing tools.
