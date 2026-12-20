# Inspect the private studio · M3 D1

For D1 leave **Enable editing** off. For the D2 editor follow [Create and reconnect a rack](rack-configuration.md).

Use Bash in three terminals at the repository root. This walkthrough uses the real muted workers. Only the manager CLI changes the private graph. Both windows are viewers. No sound should come from the racks.

## 1. Start the studio

Follow [steps 1 and 2 of the C4 walkthrough](rack-recovery.md#1-start-the-server), including the release build, private fixture exports, import, manager and review functions. Stop at the first inactive review. Use a fresh import to see the new example labels. Keep terminal one open. Use terminal two for all commands starting with `review` or `action`.

## 2. Attach the windows

In terminal three paste the two exports printed by the starter. Keep the desktop Wayland socket address while giving Shoal the private manager's runtime directory.

```bash
root=$(dirname "${SHOAL_TEST_SOCKET:?paste both fixture exports}")
display=${WAYLAND_DISPLAY:?use a Wayland terminal}
[[ $display = /* ]] || display="$XDG_RUNTIME_DIR/$display"
rack_view() {
    WAYLAND_DISPLAY="$display" XDG_RUNTIME_DIR="$root" \
    XDG_DATA_HOME="$root/data" XDG_STATE_HOME="$root" \
    target/release/shoal --remote "$SHOAL_TEST_SOCKET" --gui --session review --attach
}
rack_view &
rack_view &
```

Both should say **Managed · view**. If the manager is unavailable, check the private runtime directory, remote and session, then press **R**. Omitting `--attach` opens the standalone patchbay without the manager's rack information.

Expect [16 links and Racks 0/3](reports/M3-D1/inactive.png). Open Matrix. Its five ports are declared, all disabled. No rack cards should be present.

## 3. Inspect the live bindings

In terminal two run `action activate`. Once both windows show 19 links, run `review`. For each subsequent action use the ticket from the latest review. If refused, review the change before deciding again.

- In one window use **Racks → Matrix** and **Centre node**. In the other try **Ctrl+F**, type **Aux B** and press **Enter**. Select Aux A, then Aux B. Both read AUX0. Each highlights a different input. Expand **Identifiers and diagnostics** and compare the selected port's UUID, machine name, serial and token with the other input and the CLI snapshot in `$root/review.json`.
- Use **Centre node** to see all incident connections. Inspect the **Managed** links, then use **Go to peer** from the rack panel. Check **Routes** for the external App0 connection, paused right leg and missing late endpoint. Verify Voice has 1 input and 1 output, Stereo 2 and 2, Matrix 3 and 2. The amber safety mute remains in force even when PipeWire reports running.
- Leave Matrix open before the next step. Try independently panning the second window, closing it and launching `rack_view &` again. No workers or links should change.

## 4. Follow recovery

Run each row in terminal two only after the preceding state has settled. Inspect the results of each review before issuing the next action.

| Command | Expected result |
| --- | --- |
| `action pause mix` | 19 links. The cable remains present and repair is paused. |
| `review` | Inspect every incident link before releasing Matrix. |
| `action rack-stop "$matrix" --release` | [17 links](reports/M3-D1/stopped.png). Matrix disappears from the graph. The definition remains with zero verified ports. |
| `review` | Check that feed is waiting and mix paused. |
| `action rack-restart "$matrix"` | [18 links](reports/M3-D1/paused.png). Only feed returns. Select Program to centre the replacement. |
| `review` | Compare Matrix's fresh worker generation and serials with its unchanged UUID. Voice and Stereo should retain theirs. |
| `action resume mix` | [19 links](reports/M3-D1/restored.png). Main mix returns. |

Numeric PipeWire IDs can repeat. The [automated checks](reports/M3-D1.md) cover forced worker loss and divergence separately. There is no need to kill a worker manually.

## 5. Finish

In terminal two run `review`, then `action stop --release` after checking the links, then `wait "$manager"`. Expect both windows to report disconnection. Close them and stop the starter with Ctrl+C in terminal one. The private session is disposable.
