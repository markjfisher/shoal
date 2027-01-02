# Distributed studio

[Roadmap](../roadmap.md#ideas-and-deferred-work) · Long-term design intent only. No delivery commitment or change to the agreed milestones.

A musician could control a headless studio from a laptop, route MIDI from another room, or run an instrument rack on a second computer. Each capability should be useful independently. A single-machine studio should continue to work offline with the current GUI, service and workers. **No network listeners, discovery, registration or remote access by default.**

## Three independent capabilities

### Remote management

Let a GUI pair with a chosen Shoal service and inspect or edit its routing, sessions, racks, parameters and mixer, including performance monitoring. The server keeps processing audio on its own hardware when the GUI disconnects. Viewing a meter or changing a send requires no audio stream to the laptop.

Keep the service authoritative for configuration, routing intent, session files and accepted edits. Preserve View and Managed Edit permissions, revision checks and conflicts across local and remote clients. On reconnect fetch current state before retrying an uncertain operation. Distinguish server files from explicit uploads and downloads in file choosers. A GUI path has no implied meaning on the server.

### Network audio and MIDI endpoints

Treat a remote source or destination as a graph endpoint with named, typed ports. Reuse route selection, channel matching, feedback checks, saved intent and unavailable-device handling. For example, a keyboard in another room could play a local instrument without granting its machine permission to edit the studio.

First evaluate PipeWire's [NetJACK2 manager](https://docs.pipewire.org/page_module_netjack2_manager.html) and [driver](https://docs.pipewire.org/page_module_netjack2_driver.html). Start with explicitly provisioned streams and check audio and MIDI interoperability, stable identification, reconnection, automatic linking, timing and access controls. Document any concrete gap before considering a Shoal-specific media transport. Discovering a stream grants no control or plugin privileges.

### Remote processing agents

A possible `shoal-bridge` application could register with an authorised service and advertise its machine identity, supported formats, local catalogue, sample rates, processing capacity and editor availability. Explore Linux with native plugins or yabridge and Windows with native VST3. A locally controlled studio could use an agent without offering remote GUI access.

Start with explicit placement of a **complete top-level rack**. Keep subracks, internal cables, returns and mixer processing together on the agent. Only rack boundaries cross machines. A keyboard could send MIDI to a remote synth and effects chain and receive stereo audio back. Adding another effect inside the rack would add no network trip. The agent supervises its local processors and exchanges boundary media, parameter changes, state and telemetry with the service. Study [AudioGridder](https://audiogridder.com/) for practical experience with remote plugin hosting and editor streaming.

## How this fits Shoal

| Existing boundary | Direction to investigate |
|---|---|
| [Sessions](sessions.md) and [rack ports](universal-racks.md) | Keep stable rack, processor and port identities across placement changes. Associate machine-local endpoints with a paired machine identity and stable endpoint ID. Addresses, display names, PipeWire IDs and PIDs can change. Preserve existing sessions as local by default. |
| [Service and worker IPC](../delivered/015-studio-ipc.md) | Reuse bounded snapshots, on-demand details, small edits and revision checks. Keep same-user sockets, shared memory, process handles and watchdogs local to each machine. A remote peer needs separate authentication and failure handling. Never expose a worker socket directly. |
| [Discovery](../delivered/014-discovery.md) and [state recovery](native-patch-sync.md) | Resolve plugins on the executing machine. Check format and class, version, build evidence, ports, parameters, required assets and licensing there. Verify saved state in a fresh instance before activation. A matching name or VST3 ID alone cannot establish portability between Wine and Windows. |
| [Native editors](../delivered/006-vst3-clap.md) and [headless operation](headless.md) | Keep display requirements local to the plugin host. Ordinary parameter control should work without editor streaming. Consider separately authorised window streaming and input only where supported. An editor disconnect should leave healthy DSP running. |

Keep the current session and local IPC formats until a concrete experiment demonstrates a need for change. Avoid introducing a common network worker abstraction in advance.

## Operating constraints

- **Trust.** Require explicit pairing, authenticated and protected connections, revocation and separate authority to observe, edit, exchange media, host a rack or interact with an editor. Session import cannot authorise a machine, trust plugin code or transfer a licence. Check the security properties of each chosen transport independently.
- **Timing.** Keep control, time-sensitive audio/MIDI and optional editor traffic independently bounded. No network waits in audio callbacks. Establish a clock reference, measure drift between interfaces, timestamp MIDI against audio and test buffer sizes, jitter, loss and rate correction. Measure round-trip delay separately from plugin latency. Consider alignment only where paths recombine, preserving intentional delays and independent local monitoring. Retain [rack compensation](latency.md) without counting the same delay twice.
- **Failure and recovery.** Track machine health and rack execution generations. On loss, silence affected returns safely, release held notes where possible and retain routes and the last verified configuration. Keep unrelated local audio running. Reject late packets, edits and snapshots from retired owners. Before resuming, confirm the current assignment, identity, compatibility, clock and verified revision. Surface uncertain pending edits for recovery. Avoid duplicate playback or automatic migration to a different plugin build.
- **Monitoring.** Extend [Performance](../delivered/017-performance.md) with machine and rack attribution. Separate DSP load and deadline misses from network delay, jitter, loss and stale telemetry. Bound collection and mark sampling gaps.

## Evidence before adoption

Test each capability separately. Disconnect one of two controllers during an edit and check conflict handling and uninterrupted server audio. Reconnect a network instrument after an address change and check port identity, note release and timing. Disconnect an agent during a state save, then return it with an incompatible build. Confirm that local monitoring continues, the last verified state survives and only one compatible worker can resume the rack. Repeat the local-only workflow with networking disabled.
