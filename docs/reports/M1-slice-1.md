# M1 Slice 1 · Read-only patchbay

17 December 2026 · [Specification](../milestones/M1.md) · [Scored run](M1-slice-1/results.txt)

**Isolated acceptance passed. Awaiting owner review.** The application displays confirmed PipeWire topology and has no patching interface. The screenshots show synthetic endpoints. The production server was not used for testing. No Slice 2 work has started.

## Try the desktop graph

From the repository root in your normal Hyprland session, run

```sh
cargo run --locked --features gui -- --remote "$XDG_RUNTIME_DIR/pipewire-0" --gui
```

Use the actual absolute socket if your server has another name. No starter script is needed for the desktop. For the private graph, follow [the starter instructions](../walkthroughs.md#try-shoal-with-a-private-server) and use `"$SHOAL_TEST_SOCKET"` instead.

Maximize the window. Check whether the Clarett's device association, AUX channel labels, sink monitors and virtual source inputs are clear. Hover over a port to read its full name, format and every observed peer. In particular, try tracing the two processed microphone destinations and both contributors to the Discord effects input. These are presentation checks only. No changes to existing routes are necessary. Close the window to exit.

[![Live synthetic PipeWire graph at 1920×1080](M1-slice-1/overview.png)](M1-slice-1/overview.png)

| Native Wayland capture | Generation / revision | Evidence |
|---|---|---|
| [Overview](M1-slice-1/overview.png) and [port details](M1-slice-1/detail.png) | 1 / 2 | Baseline graph, AUX0 fan-out, two contributors per Games playback port, unlinked MIDI input. A synthetic pointer event triggered the actual tooltip. |
| [Arrival](M1-slice-1/arrival.png) | 1 / 7 | Controller added the temporary sink, four ports and a link. The canvas now shows 23 nodes, 91 ports and 17 links. |
| [Incomplete](M1-slice-1/incomplete.png) | 1 / 42 | Unresolved device reference, stale view retained and dimmed. Restoring the reference recovered live display. |
| [Hardware-style fixture](M1-slice-1/hardware.png) | 1 / 44 | Three HW output flags and a second, unattached Device. No fabricated ports on the spare device. |
| [Server lost](M1-slice-1/disconnected.png) | 1 / 151 | Last view clearly stale after server death, explicit Retry available. |
| [3840×2160](M1-slice-1/large.png) | 4 / 2 | Baseline restored after three explicit reconnects. |

## Measured acceptance

The [GUI suite](../../tests/m1/check.py) runs in a temporary Sway 1.12 Wayland compositor with XWayland disabled, scale 1, pixman compositing and Mesa 26.3.1 software OpenGL. Arch Linux x86-64, PipeWire 1.6.12, Rust 1.98.1, Python 3.14.10, grim 1.5.0 and wtype 0.4. The GUI uses eframe's glow backend. Results are from an instrumented debug build.

| Check | Result |
|---|---|
| R01, R09 · Initial paint | 10/10 cold processes matched 1 Device, 22 Nodes, 87 Ports and 16 Links. Median 152.845 ms, maximum 192.637 ms against 5 s. |
| R01, R09 · Changes | 25/25 exact matches in one window. Median 17.229 ms, maximum 98.710 ms against 2 s. Five cycles each added a node, added a link, changed the description in place, removed the link and removed the node. |
| R01, R12 · Audit | Zero unexpected global lifecycle changes during baseline and churn. Independent monitor observed 70 Port, 20 Node and 5 Link info updates consistent with controller actions. Metadata and configuration unchanged. No unstable reference interval. |
| R10, R12 · Health | Incomplete state in 20.536 ms. Missing socket reported in 84.688 ms. Silent socket reached synchronization in 82.909 ms and timed out at 4,063.661 ms. Stopping an established server without closing the socket triggered heartbeat timeout in 4,557.583 ms. All within 5 s. |
| R01, R12 · Recovery | Server termination detected in 18.402 and 19.059 ms outside the pause test. Three explicit R-key retries against the same restarted socket matched fresh references in 152.932, 153.263 and 152.042 ms. Generation advanced on each retry. |
| R09, R12 · Backpressure | Two 2.0001 s pauses with 105 confirmed property changes each. Worker revision advanced by 53 and 54 respectively. First resumed paint showed the final live view in 8.513 ms and the disconnected view in 21.027 ms. One replaceable view slot and one queued wakeup by construction. Offline burst test observed one wake and only the latest view. |

The harness compares the records submitted by the canvas and the actual node/port pairs used to draw each wire against normalized bracketing pw-dump snapshots and pw-link input, output and link listings. A final glow paint callback emits the test export. Times use monotonic receipt of that callback's line, including serialization and pipe transfer, before any guarantee of physical display scanout. The [raw log](M1-slice-1/results.txt) includes every scored revision and timing. The independent screenshots check the resulting pixels.

## Architecture and toolkit decision

- `9220515b` updates Cargo.toml, Cargo.lock, src/main.rs, src/model.rs and [src/observe.rs](../../src/observe.rs). One native observer supplies CLI or GUI, retaining the CLI schema and explicit socket requirement. Registry and bind barriers precede publication. A heartbeat every 500 ms has a 4 s response deadline. Incomplete relationships never replace a good graph.
- [src/feed.rs](../../src/feed.rs) publishes immutable snapshots at most 60 times per second during normal updates. Health changes bypass throttling. The worker reduces every event and replaces the pending view. Painting holds no slot lock. A bounded wake relay keeps toolkit calls off the observer thread. Explicit retry creates a new subscription, isolating late deliveries.
- [src/graph.rs](../../src/graph.rs) owns toolkit-independent projection and automatic layout. Generation, binding incarnation and global ID identify items. A pin also carries its parent identity. Serial numbers stay in the records. [src/gui](../../src/gui) draws cards and wires, reports connection health and contains opt-in QA hooks. There is no command path to edit the graph. Future pending operations must remain separate from confirmed wires.
- `9e24b4fd` extends tests/m0/check.py and tests/m0/server.c for restart, synthetic physical flags, incomplete references and load. Only the private controller changes the test graph. tests/m1/check.py runs the GUI acceptance suite. The reporting change updates PROJECT.md, README.md and the M1 spec and adds this report and captures. Safe explicitly selected external removal remains deferred R02 functionality.

**Recommendation for review.** Retain the custom egui trial. It preserved separate identities for two links sharing a pair through redraw, pin reordering, ID reuse and offline command-drag, removal, secondary click and Escape events. Overlaid links remain individually listed in the port tooltip. The [snarl evaluation](../milestones/M1.md#canvas-decision-before-adoption) identified local topology edits that would need additional controls. No second toolkit was implemented.

The only added direct dependency is optional eframe 0.38.1, pinned with default fonts, glow and Wayland. Default features, persistence, clipboard, X11, wgpu and accessibility integration are disabled in eframe. The CLI remains the default build. The Linux Cargo tree grew from 56 to 171 distinct package/version entries including Shoal when enabling GUI. Cargo metadata lists MIT or Apache-2.0 for eframe and egui. Font assets carry additional terms including OFL and Ubuntu Font Licence. This is preliminary screening, with licensing and packaging still open.

## Reproduction and limitations

Run sequentially from the repository root. The CLI and GUI builds share the same target executable.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python tests/m0/check.py
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked --all-features
cargo build --locked --features gui-qa
python tests/m1/check.py
cargo build --locked --features gui
```

All final commands exited 0. CLI tests passed 10/10 and all-feature tests 12/12. Original M0 integration passed 10 snapshots and 25 changes, including the negative tests. During development, rebuilding the CLI concurrently replaced the executable mid-suite. The sequential rerun passed. The headless seat lacked a physical pointer, so the QA-only input hook supplies deterministic hover. The first capture revealed a missing arrow glyph. The revised tooltip uses words and peer names. The CLI and GUI suites counted 52 and 178 known optional Latency/Tag diagnostics respectively. No required fields were excluded.

Denied bind and malformed data are offline injections. Physical flags are synthetic. Actual Hyprland scaling, GPU performance, owner usability and real hardware visibility remain unverified. Long names can clip, large graphs shrink to fit, and links across multiple columns may pass behind cards. Auto-layout can shift during changes. Hover exposes full names and peer identities. Pan, zoom, selection, manual layout and all patching are deferred.

**Stop for review.** Owner feedback on the overview and architecture is required before Slice 2.
