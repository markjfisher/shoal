# 018 · Universal rack ports

31 December 2026 · R03, R04, R06, R08–R10, R12 · [Design](../design/universal-racks.md) · [Operating guide](../productionizing/owner.md#managing-rack-ports) · [Roadmap](../roadmap.md)

**Steps 1 and 2 ready together for desktop acceptance.** Stage 4 performance qualification remains pending.

## Signal path and compatibility

All five templates initialise editable configurations. At the root, external audio inputs feed the graph and raw meters. Graph outputs feed mixer returns with return gain, then mixer stages and sends feed external output strips. Bypass selects a raw input or silence. Separate, preallocated raw and return planes support unequal counts and zero-sized sides. A MIDI-only rack can run without audio planes. An endpoint-free rack waits stopped. No additional scheduler was needed.

Schema 8 adds an optional explicit return list. Absence preserves legacy interpretation. Opening an old rack or renaming it alone leaves its plan intact. Creation and independent port edits use schema 8. Export before upgrading if an older binary must read the session. The normal atomic save retains the previous document.

The first such edit lowers a linear chain before changing its boundary. Published input IDs stay attached to raw audio. Separate, repeatably derived return IDs carry the old wet gain, sends, processing references and mixer timing. Previously hidden instrument inputs disappear. Where a cable depended on a hidden source, an empty Mix preserves its silence and weight. A legacy MIDI-only rack with custom internal processing that cannot safely be removed is refused for review.

The limit is 64 published ports per direction including MIDI, 64 returns and 64 pins per child side. The aggregate return buffer allowance is 512 explicit returns, separate from the 512 published ports. Existing graph, timing, worker and plugin limits still apply. Session limits remain 64 MiB modern data, 80 MiB JSON, 512 KiB per native stream and 4 MiB per IPC frame.

## Editing and failure handling

- **Manage ports…** is available on the System Graph, in rack controls and on boundary cards. Add mono or stereo, rename, change channels and move rows with Up and Down. New outputs offer a matching return and unity send when space permits. A new strip starts muted. Removing it keeps the return unless the user explicitly chooses to remove an unused return.
- Child ports belong to the immediate parent and child graphs. Children inherit the existing MIDI stream. They create no further mixer, worker or external endpoint. The top-level MIDI input and optional filtered Thru work alongside audio. Multiple MIDI ports and explicit MIDI routing remain deferred.
- Drafts use stable identities. A private edit translates both ends of cables and timing references before publication. Compiled schedules retain indices. Delay history follows the port identity when positions change. Channel reassignment on an external port creates a new ID and requires disconnection. The service checks saved routes, currently observed links, mixer references, graph dependencies, feedback and worker publication size.
- An internal change can use a schedule swap and retain compatible instances and editors. Changes to published signatures, MIDI settings or required worker widths can replace just that worker. This can end notes, close its editors and drop temporary or unmanaged links. Review the warning before saving. Only eligible saved routes are restored.
- Live patch eligibility follows the actual MIDI, modular graph and single supported VST3 instance with the existing capability gate. Structural handoff waits for verified ownership release and checks the graph, worker and observation again. Pending recovery must be resolved first. There is no change to verified-only startup.
- One session-revision-bound root undo restores the definition, network and legacy assignments together. It expires on a newer save or service exit. Child changes use graph history. A replacement failure attempts rollback only on the matching revision with no pending recovery. A watchdog hold still needs explicit Restart. If a newer edit prevents rollback, inspect the fault and previous save.

## Isolated evidence

- The production Rust suite and strict Clippy passed. Tests cover all templates reaching one configuration, exact and excess channel counts including MIDI, an eight-output synthetic instrument, asymmetric 1/2/6 and 6/3/2 input/return/output paths, zero sides, raw meters, dry bypass and return gain after nonlinear processing. Legacy add, reorder, remove and reload matched the original samples, routes and processor state. Other cases cover connected hidden silence, reordering buffered delays, stale undo, recovery context, nested wiring and timing, grouping, ungrouping and version 1 template copying.
- With XWayland disabled under private headless Sway, created Pads from Instrument, added stereo inputs from the Inspector, then opened Manage ports from the Inputs card and undid the change.
- On private PipeWire, the installed Surge XT rendered notes and released them, survived instrument removal and reinsertion, then gained two audio inputs alongside MIDI. Both inputs were wired to the instrument. Removing a still-linked input was refused. After explicit disconnection and removal the saved processor bank and MIDI route matched, the graph had zero inputs, and a fresh service restart produced stereo signal from MIDI. The legacy and explicit MIDI-only tests both captured the expected filtered, transposed and remapped note events.
- With an unrelated rack metering a test tone, the return reorder retained the worker PID and took 26 ms. Changes involving a new worker took 142–150 ms to verified binding and receipt in this small fixture. These elapsed times include CLI and polling, and do not measure the audible gap. A deliberately killed private worker entered a hold and could be restarted. The other worker kept its PID and signal at the sample points. Removing the worker executable from a disposable kit forced replacement failure and restored the previous saved definition, graph and routes.
- The release capacity fixture used four Pigments-sized banks, two 446,100-byte component banks, ten additional effects and ten presets per instrument. Two runs took 97–102 ms to build and validate the edit and 638–669 ms to reconstruct the session in process. Peak test RSS was 426.6 MiB with multiple copies alive. The encoded document was 49,480,879 bytes and 56,834,306 after undo and duplication. The definition was 748 bytes, the canvas frame 206,800 bytes and the largest detail frame 4,132,250 bytes. The test checks complete reconstruction, inverse equality and duplicate save/decode. This measures management capacity, excluding DSP and desktop frame rate.

Reproduce against a staged kit with the following commands, using private test servers only.

```sh
cargo test --offline --features production
cargo clippy --offline --features production --bins --tests -- -D warnings
cargo test --offline --release --features production --bin shoal universal_studio_capacity -- --ignored --nocapture
python -Bu tests/owner/universal_ports.py
python -Bu tests/owner/instrument.py
python -Bu tests/owner/midi_processor.py
python -Bu tests/owner/midi_processor.py --explicit
```

## Remaining desktop checks

The required isolated X11 wrapper was unavailable, so native-editor testing stopped before opening a display. Pigments sizing above is synthetic. No owner session, Wine prefix or installed service was used for the private checks.

1. Export a rollback copy. On Pads with Pigments, check stopped and running edits, the sound of a sidechain-sensitive patch, MIDI, pins, aliases, mix and restart recall after removing the pair. Repeat during pending native verification and confirm retained editors on internal changes.
2. Add a second output pair, review the muted sends, then remove the pair with and without removing unused returns. Confirm connected removals identify dependencies.
3. Insert two copies of a reusable rack. Add a sidechain to one, wire and reorder it. Check independent monitoring, immediate parent pins, grouping and recall after reopening the GUI.

## Desktop follow-up · startup contention and recovery

Five instrument racks started bridged plugins within about 260 ms on the
owner desktop. Three workers missed their eight-second deadline. The service
then launched three offline copies together. All three timed out and saved
separate offline failures that blocked the ordinary Restart action. Timing
suggests contention during shared Wine startup. The logs do not isolate
which part of plugin initialisation took the time.

Automatic activation now defers offline previews until activation. Initial
large-bank or bridged VST3 loads run one rack at a time per supervisor.
The waiting workers publish their ports with output inhibited. The
eight-second allowance starts on dispatch. Other racks start independently.
Readiness can precede completion of the queue. Loading, failure or retirement
of one worker cannot leave a reservation behind. Existing callback and
steady-state control watchdogs remain in force.

A live failure no longer immediately triggers offline loading. A saved
offline failure requires explicit recovery. **Recover and restart…** checks
the plugin bindings and publication size before clearing that rack's offline
fault and trying the saved graph once. Automatic activation cannot clear it.
The same reviewed action is available from the rack toolbar and Inspector.

Run `python -Bu tests/owner/startup.py` with the staged kit, Bubblewrap and
ZamAutoSat VST3. The private test uses a delayed Linux plugin with a
synthetic bridge companion. It checks two waiting racks, immediate ordinary
rack startup, a forced timeout, queue progress, absence of automatic offline
retry and a saved offline fault across service restart. One explicit retry
restored all workers with byte-identical session JSON. Desktop testing with the real instrument collection confirmed that ordinary racks start immediately while expensive instruments load progressively.

## Mixer follow-up

The [matrix and Inspector](../productionizing/owner.md#editing-mixer-sends)
edit the existing output mix. Creation and deletion propose just the affected
output through the checked map preview and publication path. Existing levels
use the scalar path. Repeated previews require the same output address and
the last accepted lease ticket. One request can be outstanding and the drag
retains the latest target. Release commits once, cancellation drops the
preview, and a changed worker generation or revision cancels the gesture.
Undo retains one acknowledged inverse including the original send position.
A newer revision invalidates it. Bypass source changes retain explicit review.
No session schema, DSP or graph routing changes are involved.

**Private checks**

- Build with `cargo build --features gui-qa,service-qa --bin shoal` and run
  `python -Bu tests/m3/matrix.py`. The attached GUI exercises inline and
  Inspector entry, invalid values, Escape, signed levels, unity, Delete,
  undo, slider and cell previews, advanced routing and stale drafts. The
  saved files stay unchanged during previews. Release advances the revision
  once and preserves the previous save. Worker identities and links stay put.
- Run `python -Bu tests/owner/mixer_sends.py` after `scripts/package-studio`.
  With a private PipeWire test signal feeding two equal returns, a +0.5 send
  produced 0.5 of the input peak. Adding −0.5 produced silence. Changing it
  to +0.25 produced 0.75 before and after restarting the private service.
  Removal restored 0.5. The original bypass source remained intact.
- A draft naming test checks that return names follow output IDs across
  reordering and stop following after an independent rename.

Desktop review remains open. Visualising the mix in the processing graph
is a separate backlog item.

## Startup with stopped neighbours

A shared bus could remain safety-muted at startup when an enabled route
connected it to a stopped rack. The running worker had valid input levels
and active playback links. Its initial render permission still waited
for the absent branch.

The live check now permits a waiting, unresolved route with no link or
feedback risk when its opposite endpoint is a held rack with no worker,
reported failure or matching PipeWire node. This applies to incoming and
outgoing branches. The planner keeps the route for normal reconnection.
Existing checks for active owned links, hardware, pending changes and
feedback remain in force. The durable hold set records IDs without the
original reason. After a service restart a held peer stays offline even
when an earlier fault caused the hold. This change grants it no permission
to start. See [Stopping unused racks](../productionizing/owner.md#stopping-unused-racks).

On private PipeWire, `tests/owner/stopped_peer.py` reproduced zero output
on the previous kit. The corrected kit passed synthetic audio after a
service restart with both neighbours stopped. Both routes reconnected
without replacing the bus worker or rewriting the session.
`tests/production/restart.py` covered missing hardware, restoration of
39 routes and five racks, explicit pauses and faults.
