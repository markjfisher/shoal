# 005 · Floating LV2 editors

23 December 2026 · R05–08, R12 · Owner accepted for RNNoise mono

[Operating guide](../productionizing/owner.md#floating-lv2-editors) · [Delivery index](README.md)

The rack inspector can open one floating LV2 X11 editor at a time. The GUI starts a disposable helper that verifies the selected bundle and plugin URI. Closing the rack ends that helper. The service can still run headless. An unsupported editor, a crash or a missed heartbeat leaves the generic inspector available.

The helper receives control values over a private socket. Shoal validates incoming edits against the selected processor, keeps the latest value per control during a drag and submits changes after 120 ms of inactivity through the existing saved parameter transaction. It waits for confirmation before submitting the next change. Generic control changes and available scalar output readings flow back to the editor. Session files need no migration.

## Compatibility

- Supports X11UI plugins with audio and scalar control ports and compatible host features. Other toolkits, general event protocols, arbitrary private editor state and embedded windows remain outside this delivery.
- RNNoise mono needs instance access. Its editor uses an isolated instance with silent input to exchange supported settings. Its internal statistics describe that copy. Use Shoal’s meters for live levels.
- ZamComp sent an Attack value above its declared 100 ms maximum during a drag. Shoal returns the last valid value and shows a warning.

## Evidence

On a private Wayland compositor with XWayland, RNNoise mono and ZamComp opened, displayed host adjustments, sent changes from pointer input and closed cleanly. The focused GUI test covers valid input, invalid values, unknown indices, malformed messages and read-only ports. Production Clippy passed.

The private window check did not exercise the running studio.

## Desktop follow-up

The existing Voice rack uses LADSPA. The owner added RNNoise mono LV2 to a separate unconnected Editor Test rack and confirmed its native window opened after restoring the missing desktop X11 socket path.

Editor Test also reported native worker exit 8. This code covers multiple control and preparation failures. A private replay of the saved rack before and after plugin insertion reproduced a full schedule queue when a further control edit arrived without an intervening audio callback. That demonstrates a failure path, though the original exit did not record its precise cause.

Idle workers can now replace an unconsumed graph update. The first callback applies the latest revision. A running rack still rejects a second outstanding schedule. The saved-rack replay passed after the change. Six focused worker tests passed, including repeated idle edits, live schedule handover and checks for allocations on the audio thread. The change leaves existing recovery holds in place.

### Editing a stopped rack

The owner saw the RNNoise window disappear during a threshold change. The service had refused the edit because Editor Test retained its restart hold. The GUI then closed the helper and hid the reason behind an unconfirmed change warning.

Production now permits saved processor controls on a held rack after its node has disappeared. The same checks run before and after state capture. This leaves the hold intact. Temporary mixer changes, structural edits and conflicting bindings retain their restrictions. A definite refusal returns saved values to the open editor and reports the reason. An uncertain outcome still requires verification.

A private service reproduced the exact refusal with a copy of Editor Test. The corrected release accepted 61% and 65%, validated the resulting session and retained the stopped worker state and hold.

### Owner acceptance

The owner confirmed that dragging RNNoise controls updated the Shoal inspector, reopening the editor retained the settings and a change made in Shoal appeared in the native window. This accepts the RNNoise mono LV2 workflow. The desktop check did not establish service-restart persistence, all LV2 editor compatibility or live statistics from the isolated copy.
