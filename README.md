# Shoal

A PipeWire-native modular audio patchbay, plugin host and effects rack manager for Linux.

**The inventory CLI is read-only. The Wayland patchbay starts read-only and supports opt-in temporary audio links.** See the [charter](PROJECT.md), [discovery](docs/discovery.md), [M0 specification](docs/milestones/M0.md) and [acceptance report](docs/reports/M0.md).

## View your desktop graph

From the repository root in your normal Wayland session, run

```sh
cargo run --locked --release --features gui -- --remote "$XDG_RUNTIME_DIR/pipewire-0" --gui
```

Leave **Read only** selected on the desktop during M1 review. Use [the private fixture](#try-shoal-with-a-private-server) for patching. This command selects the usual desktop PipeWire socket explicitly. For a custom runtime, substitute the absolute socket path. No fixture, elevated privileges or changes to your running audio setup are needed. The optional GUI uses Wayland and OpenGL/EGL. The first build also compiles the windowing and graphics dependencies.

Hover over a node, port or device for full details. Inputs are on the left and outputs on the right. Round pins represent audio. Square pins carry a type label. Filled pins have observed links. Wire colour follows the output channel for active links. Other states have text labels. Device numbers refer to the strip at the bottom. If the server disconnects, Shoal dims the last confirmed view. Use **Retry** or **R** to reconnect to the same socket. Close the window normally to quit.

### Navigate and inspect

| Action | Control |
|---|---|
| Zoom around the pointer | Scroll over the canvas |
| Pan | Drag the background, middle-drag anywhere on the canvas or hold Space and drag |
| Fit the current arrangement | **F** or **Fit all** |
| Return to 100% | **1** or click the zoom percentage |
| Inspect | Click a node, port or wire. Follow a connection by clicking its peer in the inspector |
| Centre and enlarge | Double-click a node or press **Enter** with a selection |
| Search | **Ctrl+F**, then click a result or press **Enter** for the first match |
| Move a group | Shift-click or Ctrl-click headers to toggle membership, then drag a selected header |
| Cancel a drag, dismiss search or clear selection | **Esc** |
| Undo or redo layout | **Ctrl+Z** or **Ctrl+Shift+Z** |
| Rebuild the layout | **Home** or **Reset** |

Hover or select to highlight related links. Below 83⅓% zoom, enlarge a node before targeting its ports. Search includes raw names, descriptions, channel labels and IDs. Use **Fit all** to find new arrivals outside the current view. Layout changes last until reconnect or exit. Layout undo and redo only affect node placement.

See the [M1 specification](docs/milestones/M1.md), [Slice 1 evidence](docs/reports/M1-slice-1.md), [Slice 2 results](docs/reports/M1-slice-2.md) and [Slice 3 patching evidence](docs/reports/M1-slice-3.md).

## Build and test

Use stable Rust on Arch x86-64 with a C compiler, libclang, pkg-config and PipeWire/SPA headers. The isolated acceptance suite also needs Python 3, GNU stdbuf, pw-dump, pw-link, pw-mididump and an executable temporary directory under /tmp. Run from the repository root without elevated privileges.

```sh
cargo build --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python tests/m0/check.py
```

The last command builds a disposable server, verifies its private socket and process identity, creates synthetic topology, runs the CLI and reference tools against that server, then tears it down. No desktop audio session is needed. Only the fixture controller changes the private graph.

## Try Shoal with a private server

In **terminal 1**, run this from the repository root and leave it running.

```sh
./scripts/start-fixture
```

The starter checks the same synthetic graph as M0 and prints a block of commands. In **terminal 2**, also at the repository root, copy the printed `export SHOAL_TEST_SOCKET=...` line. Then open the graphical view, take a snapshot or watch for changes.

```sh
cargo run --locked --release --features gui -- --remote "$SHOAL_TEST_SOCKET" --gui
cargo run --locked -- --remote "$SHOAL_TEST_SOCKET"
cargo run --locked -- --remote "$SHOAL_TEST_SOCKET" --watch 60
```

For a shorter node list with optional `jq`, run

```sh
cargo run --locked --release --features gui -- --remote "$SHOAL_TEST_SOCKET" --gui
cargo run --locked -- --remote "$SHOAL_TEST_SOCKET" |
  jq '.objects[] | select(.type == "Node") | {id, name, class, state}'
```

The private Unix socket needs no TCP port. The fixture starts with 1 device, 22 nodes, 87 ports and 16 links. It stays still until something changes, so watch can print just the initial snapshot. The starter skips the automated suite and its deliberate server failure.

Stop the watch first, then press **Ctrl+C in terminal 1** to remove the server and temporary files. A running watch will report connection loss if you stop the server first. Copy the new export each time you restart. The variable only affects commands that explicitly use it.

### Patch the private fixture

Verify the window says **shoal-m0** and shows 16 links. The initial **Read only** button is at the upper right. Click it, check that the full socket path matches the starter output, then choose **Enable for this connection**.

1. Drag **Games sink** output `monitor_FL` to **Recorder sink** input `playback_FL`. If the pins are too small, zoom in first. Esc cancels a drag.
2. Select **Stereo pair**. Check FL to FL and FR to FR, then click **Connect**. Each leg has its own result. Expect 18 links and **Temporary · 2**. Click **Done**.
3. Click the wire between the cards. If several wires are close, choose the specific link by ID and endpoints. Verify the state, serial and ownership. Another way to reach the link is to select its port and click **Inspect temporary link** in the inspector.
4. Choose **Review disconnection**, check **Stereo pair**, then **Disconnect**. Verify 16 links and **Temporary · 0**. Leaving stereo unchecked removes only the selected link.

Try dragging from a monitor to an input of the same sink. Shoal should refuse the feedback path. For a separate test of an actual second-leg failure see [the owner checklist](docs/reports/M1-slice-3.md#owner-review).

Clicking the mode button again returns to read-only and keeps any existing temporary links. They disappear when Shoal disconnects. Reconnecting starts read-only with no replay. Existing external links remain inspectable. Extra contributors to an occupied input require explicit confirmation. The server determines actual signal behaviour.

## Inventory CLI

For an isolated server, supply the absolute Unix socket path explicitly. The CLI has no implicit default or reconnect. Example invocations assume the test server is already running and `SHOAL_TEST_SOCKET` names its socket.

```sh
target/debug/shoal --remote "$SHOAL_TEST_SOCKET"
target/debug/shoal --remote "$SHOAL_TEST_SOCKET" --watch 5
```

The first form emits one JSON line. Watch accepts 1–3600 seconds from first snapshot and emits full replacement snapshots on change. Read stdout continuously. The last line is the final reduced view on successful exit. Changes within a dispatch may coalesce. Diagnostics go to stderr. A nonzero exit invalidates reliance on the stream as current.

Schema 1 includes a process-local connection generation (1 for the single connection), sequence starting at 0, completeness and objects sorted by global ID. Permissions are native PipeWire bit masks. Port `local_id` is separate from the global ID used by links. Unknown optional fields are null. Media classification uses `format.dsp` evidence, with the original format retained. No IDs are persistent. Completeness covers visible Device, Node, Port and Link records at the observed sync boundary. It cannot establish visibility of objects hidden by server policy.
