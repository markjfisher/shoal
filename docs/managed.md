# Managed patchbay · private Hyprland review

Use two terminals in the repository root, in a normal user session. This walkthrough keeps the review document separate from existing sessions. Use only the private socket printed for this run.

## Start a disposable session

In terminal 1 run the fixture and leave it running.

```sh
./scripts/start-fixture
```

In a fresh Bash shell in terminal 2, paste **only the printed export SHOAL_TEST_SOCKET line**. The following builds one binary with both entry points. The service can also be built independently with the service feature.

```bash
cargo build --locked --release --features gui
review=$(mktemp -d)
export XDG_DATA_HOME="$review/data" XDG_STATE_HOME="$review/state"
binary="$PWD/target/release/shoal"
private_socket="${SHOAL_TEST_SOCKET:?paste the private socket export first}"
shoal_manager() { "$binary" --remote "$private_socket" --session studio "$@"; }
shoal_window() { "$binary" --remote "$private_socket" --gui --session studio --attach; }
"$binary" --import tests/m2/sessions/v1.json studio
shoal_manager serve &
manager_pid=$!
shoal_window &
```

Review the initial plan before activating. The sample has 16 external links. One satisfies an existing intention, Games left to Recorder left is ready, the right route is paused and a late sink is missing. Activation should add exactly one service-owned link. The manager keeps working while the window is in view mode. Grant editing separately. If the GUI starts first, retry after the service is ready.

## Five owner checks

Try these without consulting the notes below. Record pass or fail for each, any unintended changes and whether the workflow felt natural. Keep the Games to Recorder left link available for the last check.

1. Select individual crossing wires and identify both endpoints.
2. Align three nodes within a mixed selection and undo the alignment while preserving routing.
3. Save a named view, close the window, run `shoal_window &` again and recover the view. Check the same managed link is still present and editing is off.
4. Create a separate managed connection. Explain and exercise protected deletion of a selection containing both owned and external connections. Remove just the intended managed connection and confirm its saved route is gone.
5. Simulate an outside client removing the Games left link using the following command in terminal 2. Inspect the resulting route, verify that it stays paused, then restore it in Shoal.

```bash
if [[ "$private_socket" == /tmp/shoal-*/shoal-m0 && -S "$private_socket" ]]; then
    pw-link -r "$private_socket" -d games_sink:monitor_FL recorder_sink:playback_FL
fi
```

Run `shoal_manager status` at any point to compare intent, confirmed serials and ownership. Exit 1 is expected while the late endpoint is unresolved. The stock fixture has no physical audio output. The separate [signal test](reports/M2-slice-D.md#d2--measured-audio-continuity) checks actual buffers.

## Reference after the checks

- **Managed · view** opens Routes. Activation authorizes the reviewed plan. **Enable managed edits** grants this window permission to save gestures. Click **Managed · edit** to return to viewing. Closing the GUI leaves the manager running.
- Drag to save immediately. Stereo starts off. A compatible pair previews two cables. A pre-existing companion retains its original ownership. A duplicate gesture does nothing. Inspect a suitable external wire and use **Manage this route** to save intent explicitly. If the external link later disappears while both endpoints remain, the route pauses.
- Select one managed wire and press Delete to remove the saved intention and live link. Multiple eligible wires have one review. Mixed or protected selections are refused in full. The selection menu can explicitly narrow them. Layout undo cannot undo routing.
- **Routes** shows the plan and current matches. Click an available endpoint to centre it. Pause retains the live link. Resume re-arms a reviewed route. Forget removes saved intent and discloses whether a live service-owned link will also be released.
- Ctrl+S saves layout and named views separately. The service owns this session's writer lock. Session switching requires leaving the attachment. Starting with just `--gui` opens the standalone window with read-only and temporary modes.

## Stop or restart

Close the GUI, run `shoal_manager status` and copy the latest value following `--expect` into the **CLI shutdown only** command below. If the state changes, review again. Stop can release all service-owned links.

```bash
shoal_manager stop --expect TOKEN
wait "$manager_pid"
```

For a restart repeat the serve, PID assignment and window commands without importing again. Review and activate again. Forgotten routes should stay absent, and paused routes should remain paused. After the final clean stop use Ctrl+C in terminal 1. The temporary review directory remains available at `echo "$review"`. Close terminal 2 to discard its temporary environment.
