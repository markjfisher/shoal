# Shoal discovery and decision proposal

17 December 2026 · Historical proposal, see [owner decisions](../PROJECT.md#owner-decisions-after-discovery--17-december-2026) · [Charter](../PROJECT.md) §8 · [Proposed M0](milestones/M0.md)

**Choose native PipeWire for observation and routing.** Start with a read-only Rust client after approval. Later expose each independently patchable rack as a PipeWire filter with declared ports. Compile its internal wiring outside the audio callback. Keep JACK as a fallback for processing, and Carla as a migration baseline and possible compatibility host. None of these choices commits us to a GUI toolkit, plugin wrapper or license today.

The strongest evidence for this boundary is the owner's graph. One microphone input becomes two outputs sent to two destinations. A second path mixes those outputs back with chat audio for recording. Merely finding two channels called “left” and “right” cannot tell us which signals are safe to send where.

## Evidence and limits

At entry, Git HEAD `0a3975ea` tracked only README.md. PROJECT.md was untracked, docs/ empty. No implementation or repository fixtures. The charter governs scope despite the README's “workstation” wording. Both files remain untouched.

Read-only local inspection on Arch x86-64 found PipeWire and pipewire-jack 1.6.12, WirePlumber 0.5.19, Carla 2.5.10, Lilv 0.28.0, LADSPA 1.17 and Hyprland 0.57.2. Sources were package metadata, installed headers, the user drop-in, a saved rack, Carla's mapped library names and server queries. No plugin was loaded by discovery. No audio was captured. No raw export, serial numbers or personal paths are checked in.

- `~/.config/pipewire/pipewire.conf.d/99-custom-sinks.conf` defines nine FL/FR sinks and three virtual sources as listed in §2.2. Only null_sink disables monitor channel volumes among the nine. Master Gain Control uses amp.so / amp_stereo with configured Gain 1.0. The Discord compressor block is commented out. These are external resources, including both master gain endpoints.
- A `pw-dump` snapshot contained 7 devices, 31 nodes, 134 ports and 45 links across the visible server. A link inspection found all 45 active. All twelve virtual endpoints and both master gain endpoints were present. MIDI and video objects also exist. Counts are observations, never constants.
- `pw-metadata -n settings` showed 48000 Hz and nominal quantum 1024, limits 32–2048, no forced rate or quantum. A subsequent `pw-top -b -n 2` showed Clarett capture driving at 1024/48000 and a game requesting 236/44100. Check the processing callback's negotiated rate independently of application format. This is not a performance baseline.

### Observed edge inventory

Each pair below counts two directed links in channel order. AUX numbers are server labels. Physical socket names, channel duplication, gains, persistence and desired ownership require confirmation. Names like Master Gain identify distinct live nodes, without implying what runs inside them.

| From | To | Links |
|---|---|---:|
| Clarett capture AUX0 | mic-boost-rn input 1 | 1 |
| mic-boost-rn outputs 1/2 | mic_sink and discord_mic_sink inputs FL/FR | 4 |
| discord_mic_sink capture | Discord Mic Reduce → discord-fx (two successive pairs) | 4 |
| discord_sink monitor | discord-fx inputs 1/2 **also fed by Reduce**, and Clarett playback AUX2/3 | 4 |
| discord-fx | recorder_sink playback and transcribe_sink input | 4 |
| recorder_sink monitor | meter | 2 |
| Clarett capture AUX1/2 | Line 4-5 Gain → games_sink playback (two successive pairs) | 4 |
| Game application | null_sink and games_sink playback | 4 |
| games, music, desktop, discord, slack and chrome sink monitors | master_sink playback, six pairs into the same two ports | 12 |
| master_sink monitor | master_gain_input | 2 |
| master_gain_output | Master Gain → Clarett playback AUX0/1 (two successive pairs) | 4 |

The six monitor pairs exist even without six active application streams. The 15-input scenario still needs a generated fixture. Do not infer that both game routes should persist, that AUX1/2 mean sockets 4/5, or that the microphone should go directly to the recorder. Monitor and filter internals are not extra PipeWire links.

### Plugin evidence changes the proposed order of proof

- `~/audio/carla/racks/mic-boost-rnnoise.carxp` (project format 2.5) saves **LV2** `http://kxstudio.sf.net/carla/plugins/audiogain` → **LADSPA** noise_suppressor_mono (9354877) → another instance of that LV2 gain. Both gain controls store 4. The first two instances also store host Volume 1.27. Do not conflate host scaling with plugin gain. This file does not establish the running rack's state or stereo expansion. Include the custom `~/audio/plugins/{ladspa,lv2}` roots alongside standard paths. A mono LV2 RNNoise bundle is also present.
- The saved suppression values are 70, 500, 0 and two zero placeholders. The mapped LADSPA file's SHA-256 is `ba2b420c76cd2f1e7684430c96fef8c533041d5f67b94060f8eeda6af1701f97`. Static strings include Placeholder. Release unknown. [Current upstream](https://github.com/werman/noise-suppression-for-voice/blob/master/README.md) requires 48 kHz, documents LADSPA Dry Mix 0 as wet and LV2/VST Mix 1 as wet, and describes 1440 samples plus retroactive grace at that rate. The LADSPA latency output is a convention. Verify the actual descriptor, release, control direction, units and measured delay before mapping anything. Reject incompatible rates with a muted path. Never force the server rate.
- Carla mapped carla.lv2, that LADSPA binary, la_LoudMax64.so (unowned by pacman) and ZamComp VST3 (zam-plugins-vst3 4.5-1). Mapping establishes presence only. **If ZamComp is required in that format, deferring all VST3 work to P1 risks blocking replacement.** Prove that one plugin early after the first host boundary is available, or agree and measure a substitute. Keep CLAP separate. Keep M4 focused on LADSPA with built-in gain for a signal test. Reserve exact saved-chain parity for LV2 plus LADSPA at M5. No roadmap change assumed.

For a fresh read-only comparison in the intended session, run these individually. Inspect locally and redact device serials, usernames, titles and application metadata before sharing. A saved main Carla project and plugin release provenance add information the registry cannot supply.

```sh
pw-dump
pw-link -lI
pw-link -oI
pw-link -iI
wpctl status -n
pw-metadata -n settings
pw-top -b -n 2
pacman -Q pipewire pipewire-jack wireplumber carla lilv ladspa hyprland zam-plugins-vst3
sha256sum "$HOME/audio/plugins/ladspa/librnnoise_ladspa.so" /usr/lib/ladspa/la_LoudMax64.so
```

## Architecture comparison

These are feasibility judgments, not passed tests. “Native” means Rust control over libpipewire with separate format adapters. JACK means a Rust JACK client on PipeWire. Carla means Rust controlling the standalone engine. A native observer can complement either fallback, at the cost of resolving two sets of identities and events.

| Requirement | Native | JACK | Carla C backend |
|---|---|---|---|
| R01 topology | Registry plus bound object info, including devices | Client/port view varies with compatibility settings, needs native supplement | External patchbay callbacks depend on engine, still need native inventory |
| R02 patching | Explicit link objects, endpoint IDs and states | Register and connect individual ports, lacks equivalent server link lifecycle | External/internal patchbay distinction and group/port IDs need translation |
| R03 restore | One observer and writer, separate intent | Need cross-API identity matching | Prevent project restore competing with Shoal |
| R04 DSP | Filter ports per declared boundary, custom scheduling inside | Dynamic per-channel ports and process callback viable | Multiple clients viable, continuous rack forces stereo |
| R05 LADSPA/LV2 | Must integrate and validate adapters | Same hosting work | Existing discovery, controls and state are a major advantage |
| R06 racks | Compile nested definitions, publish only selected boundaries | Similar internal plan behind JACK ports | Map engine modes and nested instances, prove independent state and I/O |
| R07 editors | Generic first, native per format | Same | Existing UI and bridge facilities, idle loop integration required |
| R08 service | Service owns connection and processing | Service owns activated client | Service must drive engine callbacks and idle even without GUI |
| R09 canvas | One model with logical and observed layers | Additional native projection needed | Translate callbacks without persisting engine IDs |
| R10 telemetry | Server state plus owned timing and meters | JACK timing useful, native diagnostics still needed | Combine engine peaks/runtime data with server facts |
| R11 later formats | Incremental adapters | Same | Verify exact build, format, state and bridge support |
| R12 failures | Explicit scanner, runtime isolation separate | Same | Existing bridges reduce work only where enabled and proven |
| R13 portability | Own versioned schema and instance blobs | Same | Avoid making opaque Carla projects the session contract |

**Why this choice.** [JACK port registration](https://jackaudio.org/api/group__PortFunctions.html) refutes a general fixed stereo limitation. The owner's Element experience is a host constraint. [PipeWire JACK configuration](https://docs.pipewire.org/page_man_pipewire-jack_conf_5.html) can change monitor and MIDI visibility. Adding native observation anyway makes JACK an extra dependency. If native filter buffers or scheduling fail, compare a [jack 0.14.0](https://docs.rs/crate/jack/0.14.0) client using register_port and activate_async on the same isolated 15-channel fixture. Require identical independent mapping, reconnect and timing evidence before switching DSP.

[CarlaHost.h](https://github.com/falkTX/Carla/blob/main/source/backend/CarlaHost.h) and [engine modes](https://github.com/falkTX/Carla/blob/main/source/backend/CarlaBackend.h), cross-checked against installed headers, offer a serious fallback. Single-client adds dynamic ports, multiple-client exposes plugins separately, continuous rack forces stereo, patchbay has its own graph. A standalone control handle does not establish callable DSP inside Shoal's filter. If a required plugin defeats native hosting and licensing permits, time-box a separate isolated host test to that plugin and one mono/stereo chain. Drive carla_standalone_host_init, engine init, carla_set_engine_callback, regular carla_engine_idle, carla_add_plugin, carla_show_custom_ui and project/chunk round-trip. Compare exposed ports, callback threads, UI close, crash scope and restart with no surprise external links. Reject if it requires competing routing authority or loses state. Maintaining a C++ engine, helpers, ABI and event pump for every rack would increase integration and testing cost.

[Element](https://kushview.net/product/element/) supplies the rack navigation precedent. Its internal view in the owner's setup left external patching elsewhere. [qpwgraph](https://github.com/rncbc/qpwgraph/blob/main/docs/qpwgraph_patchbay-user_manual.md) separates activation from exclusivity. Borrow visible activation, exclude exclusive pruning. [PipeWire filter-chain](https://docs.pipewire.org/page_module_filter_chain.html) already serves Master Gain well. A server module per editable chain would move foreign code and state into a different lifecycle and complicate safe edits. Leave that module alone.

## Proposed boundaries and falsifiable tests

Only the first observation test belongs to M0. Later experiments require separate review and isolated fixtures.

### Observe, then manage deliberately

1. Use [pipewire-rs 0.10.1](https://pipewire.pages.freedesktop.org/pipewire-rs/pipewire/) on one owning loop. Its proxies are thread-affine. Retain registry, proxies and listeners, copy bounded owned facts to consumers. Follow [enumeration](https://docs.pipewire.org/page_tutorial2.html), bind Device, Node, Port and Link, handle info changes, removals, permissions and errors. Merge partial updates. Use [core sync/done](https://docs.pipewire.org/group__pw__core.html) for enumeration and again for binds queued during enumeration. Match sequences, drain outstanding work with a deadline. A barrier orders requests without freezing the server. Invalidate the connection generation on disconnect.
2. Resolve runtime endpoints by generation, global ID and observed serial where available. Persist hardware identifiers plus profile/direction and port name/channel, configured virtual node.name plus class and port, or app ID/role plus user-selected discriminator. Treat serials assigned by PipeWire as transient. Missing, ambiguous or changed profiles stay pending. Never select by display text or arrival order. Test ID reuse, two identical streams and swapped channel order.
3. Later use [link-factory](https://docs.pipewire.org/page_module_link_factory.html) through core.create_object with explicit link.output.node/port and link.input.node/port, object.linger=false and retained proxies. Inspect bound link state and errors, distinguish pending, paused, active and failed. Test proxy destruction, service exit and policy recreation. Matching pre-existing edges satisfy intent without transferring ownership. Recheck identities before changes, remove only proven owned objects during reconciliation. A deliberate external disconnect needs a distinct user action with endpoint preview and revalidation. Never treat a custom property as proof of ownership.
4. Validate media, direction, channel map, duplicate and cycle risks first, including known monitor paths. Block uncertain feedback paths pending review. Require explicit fan-in and show all contributors. Stereo creation is two operations. Inject failure on leg two, compensate only the newly created first leg and report residuals. Test dry-run twice, repeated apply with zero extra edges, late devices and manual removal with [WirePlumber policy](https://pipewire.pages.freedesktop.org/wireplumber/policies/linking.html) enabled in isolation. Proposed default is to pause a manually broken route while both endpoints remain, flag conflicts and avoid retry fights. Reconnect unique returning endpoints only under armed intent. Ambiguous removal cause requires review.

### Keep rack boundaries stable

Use [pw_filter_add_port and pw_filter_get_dsp_buffer](https://docs.pipewire.org/group__pw__filter.html) for one named float DSP port per declared channel, with explicit mapping even when disconnected. The [published Rust item list](https://pipewire.pages.freedesktop.org/pipewire-rs/pipewire/all.html) does not establish a safe filter wrapper. Check generated pipewire-sys coverage against installed headers before DSP. Prefer a tiny audited binding for missing calls, checking lifetimes, callback teardown, null buffers and panic containment. No filter FFI needed for M0.

| Placement | Benefit | Cost and deciding test |
|---|---|---|
| Node per processor | External taps and server scheduling of independent work | More links, policy exposure and churn on edits. Compare graph size, deadline misses and edit interruptions |
| **Node per exposed rack** | Server schedules racks, private nested plans keep stable boundaries | One serial budget per rack, internal delay compensation and meters are ours. Test parallel paths and a deep chain |
| One global engine | Simple plan publication | Global failure domain and port aggregation undermine independent routing. Reject |

Do not charge a quantum for every node. [Latency propagation](https://docs.pipewire.org/page_latency.html) distinguishes async links and process latency. Measure impulses through serial and parallel paths and compare reported ProcessLatency with actual delay. Reject zero-delay cycles across internal and known external paths. Compile nested DAGs into per-instance plans off-thread, preallocate planes and delay lines. Publish at block boundaries by bounded single-producer/single-consumer queues, return retired plans for destruction off RT, defer swaps if retirement capacity is full. No blocking, allocation, logging, I/O or GUI calls on the callback. Coalesce controls, drop stale meter frames and count overruns.

Exercise disconnected inputs, 3 mono plus 6 stereo distinct tones, impulse, silence, mute/bypass, rate and block changes, missing buffers, idle/suspend, relink and restart. Zero available output on unsupported conditions and request non-RT rebuild. A missing microphone processor must fail silent. Verify idle racks do not keep hardware awake and edits preserve unaffected port identities. Compare against Carla under matched load, recording duration, versions, rate, quantum, CPU, RSS, callback time distribution and maxima versus frames/rate, xrun deltas and measured loopback latency. Establish the baseline before setting budgets.

### Hosting and failure boundaries

| Candidate | Evidence and next proof |
|---|---|
| [LADSPA 1.1](https://www.ladspa.org/ladspa_sdk/ladspa.h.txt) | [Rust ladspa 0.3.4](https://docs.rs/ladspa/latest/ladspa/) targets authors. Use a narrow descriptor adapter. Enumerate ladspa_descriptor until null with a cap, validate IDs, labels, hints, sample-rate scaling and port direction. Instantiate, connect_port, optional activate, run, deactivate and clean up before unloading. Test amp mono/stereo, in-place restrictions and the actual suppressor. Save controls and host settings, no presumed opaque state API. |
| [Lilv](https://gitlab.com/lv2/lilv) via [Rust lilv 0.3.1](https://docs.rs/crate/lilv/0.3.1) | Prefer the wrapper where it covers the installed C API. Inspect world_load_all and explicit bundle loading, URI collisions, required features, port symbols and latency designation. Exercise lilv_plugin_instantiate, connect/run, lilv_state_new_from_instance and restore with separate instance directories. Validate [LV2 extensions](https://lv2plug.in/ns/) including URID mapping, worker queues, Atom, block limits, state paths and presets. Reject unsupported required features before activation. Test independent duplicate instances and a missing bundle. |
| [Effekt 0.1.0](https://docs.rs/effekt/latest/effekt/) | Actual host, published 4 December 2026. Default features include VST2, disable defaults. No listed LADSPA. [LV2 source](https://docs.rs/crate/effekt-lv2/0.1.0/source/src/lib.rs) describes Lilv, URID mapping and MIDI input with no MIDI output drain. [Editor source](https://docs.rs/crate/effekt-editor/0.1.0/source/src/lib.rs) describes a separate stereo monitor instance. Neither proves live instance editing, worker support or full state recall. Evaluate the VST3 adapter against ZamComp before adopting a common abstraction. |
| [clack-host 0.2.0](https://docs.rs/crate/clack-host/0.2.0) and [vst3 0.3.0](https://docs.rs/crate/vst3/0.3.0) | CLAP host building blocks and low-level VST3 bindings respectively. Compare with Effekt on bus negotiation, event thread rules, parameter automation, state, latency changes and editor lifecycle. Binding availability alone does not deliver a host. Exclude VST2 pending need and review. |

Search standard locations plus format-specific environment paths and ordered user overrides. Report duplicate IDs and paths. Run probes in disposable helpers from the first plugin milestone with deadlines, bounded replies, crash quarantine by file fingerprint and explicit retry. Test hung, malformed and crashing fixtures. A same-user helper limits crash propagation but has user privileges. A security sandbox requires separate filesystem, socket and resource restrictions.

For trusted playback only, in-process hosting has the shortest path but a fault can kill **all** service audio. If that is unacceptable, select per-rack workers before designing DSP. Compare workers owning their own PipeWire filter against shared-memory block exchange with bounded nonblocking handoff, underrun silence and measured extra delay. Kill and stall one worker, require unrelated racks to continue, no raw microphone leak and explicit recovery. A proxy that preserves ports during worker death costs more than letting the worker's node disappear. Decide which guarantee matters.

### Service, persistence and UI

- M0 needs one executable. Use a pure model and command boundary for M1. **Introduce a persistent user process by M2** if managed links must survive GUI exit. Non-lingering links otherwise tie lifetime to the window. Even M1 must disclose temporary link lifetime or start the service earlier. By M3 it owns processing. Use a private user runtime socket with peer checks, versioned requests, revision preconditions, snapshot plus numbered deltas and resync after gaps. Test a stalled client, forced GUI death and reconnect during tones. Require continuous samples, unchanged links and converged revisions. No autostart change.
- Separate observed facts, editable intent and layout. Use versioned human-readable JSON, persistent rack/port UUIDs, per-instance state files and validated relative asset references. Write new assets first, sync a temporary manifest, rename on the same filesystem, sync the directory and retain the previous revision. Test interrupted saves, import path traversal, missing plugins and dry-run diff before activation. Undo commands must recheck live preconditions. Never serialize a server dump as routing policy.
- Try [egui](https://github.com/emilk/egui) with [egui-snarl 0.13.0](https://docs.rs/crate/egui-snarl/0.13.0) as a canvas only. Its manifest requests egui 0.37 despite 0.38.1 being available. Test horizontal routing, stable domain IDs across redraws, hover/selection at zoom, search, layout restore, missing edges and explicit internal versus server wires at owner resolution and 1920×1080. Compare frame times and input accuracy under event churn. Fall back to custom egui drawing if the widget dictates topology.
- Generic controls are the reliable baseline. [LV2 UI](https://lv2plug.in/ns/extensions/ui) plus [Suil](https://gitlab.com/lv2/suil) can bridge supported widget types. [Qt foreign windows](https://doc.qt.io/qt-6/qwindow.html#fromWinId) merit a comparison for X11 parenting but add another toolkit and event loop. [CLAP's GUI contract](https://github.com/free-audio/clap/blob/main/include/clap/ext/gui.h) specifies floating Wayland windows and X11 embedding. Do not assume a Wayland parent can take an X11 child. Test floating XWayland first, then compatible same-toolkit embedding. Verify focus, keys, scale, resize, repeated close/reopen, automation both ways and GUI loss on Hyprland. A UI needing direct instance access must run with the instance and its required main loop, or be declared unsupported. Never pass raw plugin pointers over IPC or silently edit a clone.

### License and maintenance gate

Evidence from linked upstream sources, installed headers and Arch package metadata, plus streamed Cargo.toml files from [published archives](https://static.crates.io/crates/effekt/effekt-0.1.0.crate). These are screening results, not distribution clearance.

| Component | Finding and implication |
|---|---|
| pipewire-rs 0.10.1, jack 0.14.0 | MIT wrappers. Arch PipeWire lists MIT and LGPL-2.1-or-later, pipewire-jack also lists GPL-2.0-only. Audit actual linked files separately from package-wide labels. Use upstream Rust docs and test local header compatibility. |
| LADSPA, Lilv, Suil | LADSPA SDK header LGPL-2.1-or-later, Lilv header ISC, Arch Lilv/Suil include ISC and 0BSD. Rust lilv MIT. Check generated bindings and dynamic distribution obligations. |
| Effekt, clack-host, vst3, egui, egui-snarl | MIT or Apache-2.0 options in the reviewed crates, including Effekt core, LV2, VST3 and editor manifests. Recheck selected features, transitive dependencies and SDK terms at pin time. Recent releases are evidence of activity, not stability. [Qt](https://doc.qt.io/qt-6/licensing.html) requires module-specific commercial/LGPLv3/GPL review. |
| Carla and references | Carla backend header GPL-2.0-or-later. Treat linking as a GPL compatibility decision before reuse. Review bundled dependencies and helpers independently. Element advertises GPLv3, [qpwgraph](https://github.com/rncbc/qpwgraph) GPL-2.0-or-later. Study behavior only. Werman advertises GPLv3. Keep user plugins external, especially unverified LoudMax binaries. |

Owner options include permissive MIT/Apache-2.0 for an independent implementation or a GPL-compatible copyleft distribution if Carla reuse matters. Process separation alone does not settle licensing. Prefer Arch source builds and system libraries first. Record exact versions, features, license texts and lockfile before accepting dependencies. No license selected.

## Decisions requested

1. Which saved main project reflects daily use, and which loaded plugins and versions are mandatory? Is ZamComp VST3 essential, and is measured built-in gain equivalence acceptable?
2. Which observed edges should be managed, particularly dual game routing and Discord fan-in? Confirm AUX socket mapping and any absent call/recording routes. Should manual unpatch pause restoration or be repaired automatically?
3. Is MIDI display sufficient initially, or are routing, control or plugin events essential?
4. Are generic controls plus floating editors enough? Identify any mandatory embedded editor.
5. Must a playback crash leave unrelated racks running, must affected ports survive, and are plugins trusted with user privileges?
6. Is Arch source-first acceptable, and is there a license preference or restriction on GPL dependencies?

**Stop here.** Only approval of the proposed observation boundary and isolated M0 scope should unlock the inventory proof. Later answers can remain open until their respective design gates.
