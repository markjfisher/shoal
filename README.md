# Shoal

**Installed owner studio** · [Current roadmap](docs/roadmap.md) · [Automatic startup at login](docs/productionizing/owner.md#automatic-startup-at-login) · [Qualification and limitations](docs/reports/installed.md) · [Installation, migration and rollback](docs/productionizing/owner.md). The older milestone and preview commands below describe development builds. Use the handover for the new service.

A PipeWire-native modular audio patchbay, plugin host and effects rack manager for Linux.

**The inventory CLI is read-only. The Wayland patchbay starts read-only and supports opt-in temporary or service-managed audio links.** See the [charter](PROJECT.md), [discovery](docs/discovery.md), [M0 specification](docs/milestones/M0.md) and [acceptance report](docs/reports/M0.md).

[M1 is accepted](docs/reports/M1-refinement.md). [M2](docs/milestones/M2.md) is accepted. [Slice A](docs/reports/M2-slice-A.md) is accepted. [Slice B](docs/reports/M2-slice-B-refinement.md) functionally accepted with [deferred UI defects](docs/UI-backlog.md). [Slice C](docs/reports/M2-slice-C.md) accepted following owner testing. [Slice D](docs/reports/M2-slice-D.md) accepted after 5/5 owner tasks on Hyprland.

The [M3 built-in processing specification](docs/milestones/M3.md) is approved. [Offline Slice A](docs/reports/M3-slice-A.md) is accepted. [Slice B evidence](docs/reports/M3-slice-B.md) confirmed by owner reproduction of the required suite. Worker isolation approved. [Reliability investigation](docs/reports/M3-slice-B-reliability.md) found a separate latency failure. Callback-only containment and generic Filter test results accepted. [Activation investigation](docs/reports/M3-slice-B-activation.md) localized stale delivery to the final filter-to-receiver edge. [PipeWire internals](docs/reports/M3-slice-B-internals.md) confirmed a missed first forwarding pass in one captured start. [Inactive lifecycle tests](docs/reports/M3-slice-B-lifecycle.md) found no guaranteed forwarding barrier. **Slice B is architecturally accepted for continued development. Final live audio correctness acceptance remains outstanding.** Outstanding dependencies include [PipeWire #5667](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5667) and the separate unresolved transient churn anomaly. [Revised Slice C plan](docs/milestones/M3-C.md) approved. [C1 documents and migration](docs/reports/M3-C1.md) accepted after owner reproduction. [C2 manager and CLI](docs/reports/M3-C2.md) accepted. [C3 muted supervision](docs/reports/M3-C3.md) accepted. [C4 private reconciliation](docs/reports/M3-C4.md) accepted for management. Live continuity remains failed. [Slice D delivery plan](docs/milestones/M3-D.md) approved. [D1 rack inspection](docs/reports/M3-D1.md) accepted after Hyprland review. [D2 rack configuration](docs/reports/M3-D2.md) functionally accepted. [D3 workspace plan](docs/milestones/M3-D3.md) approved. [D3a rack workspace](docs/reports/M3-D3a.md) accepted. [D3b parameter inspector](docs/reports/M3-D3b.md) accepted. [D3c output maps](docs/reports/M3-D3c.md) and [D4 offline diagnostics](docs/reports/M3-D4.md) functionally accepted on automated evidence. M3 live acceptance and D5 remain open. [Offline M4 LADSPA](docs/reports/M4.md) functionally accepted after owner testing. [M5 offline LV2 hosting](docs/reports/M5.md) functionally accepted. [M6 modular racks](docs/milestones/M6.md) implemented for [owner review](docs/reports/M6.md). [Open a private rack](docs/rack-workspace.md) · [Edit mixer targets](docs/rack-parameters.md) · [Try offline meters](docs/offline-meters.md).

## Build a microphone chain offline

[Build a reusable Voice rack](docs/modular-studio.md) with serial and parallel processing. Follow the [mixed LV2 and LADSPA walkthrough](docs/mixed-studio.md) or the [LADSPA-only walkthrough](docs/plugin-studio.md) to create Voice, add gain and RNNoise, save settings and reopen the chain. The private fixture uses synthetic input with native playback disabled.

## Headless routing service

Use the [attached rack inspector walkthrough](docs/rack-inspection.md) to follow real, safety-muted workers from two view-only windows on the isolated fixture.

For managed routing and selective restoration use the [C4 graphical walkthrough](docs/rack-recovery.md). To observe native filters on the private server follow the [C3 headless and read-only patchbay walkthrough](docs/rack-workers.md). Safety mute is enforced.

For the separate M3 C2 control experiment use the [headless rack walkthrough](docs/rack-model.md). It uses a simulated worker with live patching disabled.

Build with `cargo build --locked --release --features service`. Follow the [private fixture CLI walkthrough](docs/service.md) to preview, activate, inspect and stop a managed session. Service-owned links can disappear when the service stops. For managed editing, follow the [private GUI owner walkthrough](docs/managed.md). The gui feature includes service support. Attach explicitly with `--remote PATH --gui --session NAME --attach`.

## View your desktop graph

From the repository root in your normal Wayland session, run

```sh
cargo run --locked --release --features gui -- --remote "$XDG_RUNTIME_DIR/pipewire-0" --gui
```

Leave **Read only** selected on the desktop for inspection. Use [the private fixture](#try-shoal-with-a-private-server) for patching. This command selects the usual desktop PipeWire socket explicitly. For a custom runtime, substitute the absolute socket path. No fixture, elevated privileges or changes to your running audio setup are needed. The optional GUI uses Wayland and OpenGL/EGL. The first build also compiles the windowing and graphics dependencies.

Hover over a node, port or device for full details. Inputs are on the left and outputs on the right. Round pins represent audio. Square pins carry a type label. Filled pins have observed links. Wire colour follows the output channel for active links. Other states have text labels. Device numbers refer to the strip at the bottom. If the server disconnects, Shoal dims the last confirmed view. Use **Retry** or **R** to reconnect to the same socket. Close the window normally to quit.

### Navigate and inspect

| Action | Control |
|---|---|
| Zoom around the pointer | Scroll over the canvas |
| Pan | Middle-drag anywhere on the canvas or hold Space and left-drag |
| Box-select | Left-drag empty canvas over nodes and visible wire segments |
| Modify a box | **Shift** adds, **Ctrl** toggles and **Ctrl+Shift** subtracts |
| Toggle a node or connection | **Shift**-click or **Ctrl**-click |
| Act on a selection | Right-click a member or empty background |
| Fit the current arrangement | **F** or **Fit all** |
| Return to 100% | **1** or click the zoom percentage |
| Inspect | Click a node, port or wire. Follow a connection by clicking its peer in the inspector |
| Centre and enlarge | Double-click a node or press **Enter** with a selection |
| Search | **Ctrl+F**, then click a result or press **Enter** for the first match |
| Move a group | Shift-click or Ctrl-click headers to toggle membership, then drag a selected header |
| Cancel a drag, dismiss search or clear selection | **Esc** |
| Undo or redo layout | **Ctrl+Z** or **Ctrl+Shift+Z** |
| Rebuild the layout | **Home** or **Reset** |

Right-click a selected node to make it the alignment anchor. Use **Left**, **Centre X**, **Right**, **Top**, **Centre Y** or **Bottom** to align selected nodes. Distribution keeps the two outer nodes fixed and equalises the gaps. Mixed selections move and arrange only the nodes. **Frame selection** fits the selected bodies and cable paths.

Hover or select to highlight related links. Below 83⅓% zoom, enlarge a node before targeting its ports. Search includes raw names, descriptions, channel labels and IDs. Use **Fit all** to find new arrivals outside the current view. Use **Sessions** to keep a layout across restarts. Layout undo and redo only affect node placement.

See the [M1 specification](docs/milestones/M1.md), [Slice 1 evidence](docs/reports/M1-slice-1.md), [Slice 2 results](docs/reports/M1-slice-2.md) and [current patching evidence](docs/reports/M1-refinement.md).

### Save a layout and named views

Open **Sessions** in the footer or from the canvas context menu. The footer shows the session name and **Saved** or **Unsaved changes** when a document is open. Click that name to return to the session controls.

When attached to a live studio, **New**, **Save As**, **Import** and **Recovery** create independent sessions. Save the layout first to include recent moves in a saved copy. **Open** previews the session and shows how to switch explicitly. Switching interrupts audio. For import and export, choose a file with Zenity or enter an absolute path and press Enter.

The standalone layout workflow uses these controls.

| Action | Shortcut | Behaviour |
| --- | --- | --- |
| New | Ctrl+N | Enter a name, then **Create session**. This reserves an empty document and takes the current arrangement as a draft. |
| Open | Ctrl+O | Pick a session from the list, review the preview and choose **Open layout**. |
| Save layout | Ctrl+S | Commit positions and named views. Undo back to the saved arrangement clears the unsaved indicator. |
| Import | Ctrl+I | Browse or enter an absolute path. Check the preview, edit the suggested name and choose **Import and open**. |
| Export | Ctrl+E | Choose a new file for the last saved document. Unsaved edits are excluded. |
| Recovery | Sessions → Recovery | Review a previous save, then **Recover and open** under a fresh name. |

**Discard layout changes** restores saved positions and views while leaving live connections alone. Save and discard are disabled when clean. Save or discard before switching sessions. **Diagnostics** shows revision numbers, identity evidence, unresolved positions and the read-only plan. Weak or ambiguous identities stay movable for this run.

Use **Views** directly in the footer. Pan and zoom, enter a name and choose **Add view**. Type a new name before clicking **Rename** on a row. **Recall** navigates to a view. **Replace with current** updates one. **Delete** removes it. Save with Ctrl+S. The last camera saves automatically. **Fit all** recovers an empty viewport. Esc backs out of the chooser or dismisses a panel.

Shoal starts without a session unless you request one. With the [private server](#try-shoal-with-a-private-server) running and its socket exported, you can also reopen directly or inspect the sample document.

```sh
cargo build --locked --release --features gui
target/release/shoal --remote "$SHOAL_TEST_SOCKET" --gui --session studio
target/release/shoal --validate tests/m2/sessions/v1.json
target/release/shoal --remote "$SHOAL_TEST_SOCKET" --dry-run tests/m2/sessions/v1.json
target/release/shoal --export studio ./studio-copy.json
target/release/shoal --import ./studio-copy.json studio-copy
```

The sample dry-run returns exit 1 while its late endpoint is unresolved. CLI validation, export and import work offline. Export copies the last committed revision. Import creates an inactive session with a fresh UUID. Both protect existing destinations. Session names allow 1–100 ASCII letters, digits, hyphens or underscores. Files live under `$XDG_DATA_HOME/shoal/sessions` (default `~/.local/share/shoal/sessions`). Cameras live under `$XDG_STATE_HOME/shoal` (default `~/.local/state/shoal`).

Opening, previewing and saving layouts leave PipeWire links unchanged. Existing temporary links stay temporary. See the [owner walkthrough and regression results](docs/reports/M2-slice-B-refinement.md).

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

**Releasing over a valid input connects immediately.** Drag an output to another input to add a destination, or drag a different output to the same input to add a contributor. Existing routes stay in place. Repeating the same route does nothing.

1. With **Stereo** off, drag **Games sink** output `monitor_FL` to **Recorder sink** input `playback_FL`. Look for rings on the target and a dashed preview. Release and check for a solid wire and 17 links. Click the wire and choose **Disconnect this link** to return to 16.
2. Turn **Stereo** on in the toolbar. Repeat the drag. Two dashed cables should join matching FL and FR ports. Release to create the pair and verify 18 links. Each wire has its own inspector and **Disconnect this link** action. **Disconnect FL + FR** is available when Stereo is on and the pair is unambiguous and owned.
3. Try an AUX output with Stereo on. Only the individual cable should appear. Ambiguous, missing and non-matching channel labels keep the gesture single. If one leg already exists, drag the missing leg to complete the pair.
4. Hover over another output or a feedback path. A red cross and brief reason indicate rejection. Drop on empty canvas or press Esc to cancel. No new link should appear.

Zoom in if the ports are too small. When several wires coincide, choose by ID and endpoints. A port’s inspector lists both external and temporary links. The footer opens pending and failure details, including rollback results. See [owner testing](docs/reports/M1-refinement.md#owner-review) for a private failure test.

In the installed studio, [Delete accepts mixed wire selections](docs/productionizing/owner.md#disconnect-selected-wires) in Edit mode.

In this standalone fixture, **Delete** works with canvas focus and temporary patching enabled. One selected owned link disconnects immediately. Multiple eligible links have one review before serial removal. A node or an external link in the set blocks the whole action. Use the right-click menu to explicitly select nodes only, connections only, removable connections only or clear the selection. Check the resulting selection before deleting. Layout undo cannot restore a removed connection.

Click the mode button again to return to read-only. Existing temporary links stay until disconnected or Shoal exits. Reconnecting starts read-only without replay. External links remain inspectable. PipeWire determines actual signal behaviour.

## Inventory CLI

For an isolated server, supply the absolute Unix socket path explicitly. The CLI has no implicit default or reconnect. Example invocations assume the test server is already running and `SHOAL_TEST_SOCKET` names its socket.

```sh
target/debug/shoal --remote "$SHOAL_TEST_SOCKET"
target/debug/shoal --remote "$SHOAL_TEST_SOCKET" --watch 5
```

The first form emits one JSON line. Watch accepts 1–3600 seconds from first snapshot and emits full replacement snapshots on change. Read stdout continuously. The last line is the final reduced view on successful exit. Changes within a dispatch may coalesce. Diagnostics go to stderr. A nonzero exit invalidates reliance on the stream as current.

Schema 1 includes a process-local connection generation (1 for the single connection), sequence starting at 0, completeness and objects sorted by global ID. Permissions are native PipeWire bit masks. Port `local_id` is separate from the global ID used by links. Unknown optional fields are null. Media classification uses `format.dsp` evidence, with the original format retained. No IDs are persistent. Completeness covers visible Device, Node, Port and Link records at the observed sync boundary. It cannot establish visibility of objects hidden by server policy.
