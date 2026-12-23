# 005 · Floating LV2 editors

23 December 2026 · R05–08, R12 · Candidate for desktop review

[Operating guide](../productionizing/owner.md#floating-lv2-editors) · [Delivery index](README.md)

The rack inspector can open one floating LV2 X11 editor at a time. The GUI starts a disposable helper that verifies the selected bundle and plugin URI. Closing the rack ends that helper. The service can still run headless. An unsupported editor, a crash or a missed heartbeat leaves the generic inspector available.

The helper receives control values over a private socket. Shoal validates incoming edits against the selected processor, keeps the latest value per control during a drag and submits changes after 120 ms of inactivity through the existing saved parameter transaction. It waits for confirmation before submitting the next change. Generic control changes and available scalar output readings flow back to the editor. Session files need no migration.

## Compatibility

- Supports X11UI plugins with audio and scalar control ports and compatible host features. Other toolkits, general event protocols, arbitrary private editor state and embedded windows remain outside this delivery.
- RNNoise mono needs instance access. Its editor uses an isolated instance with silent input to exchange supported settings. Its internal statistics describe that copy. Use Shoal’s meters for live levels.
- ZamComp sent an Attack value above its declared 100 ms maximum during a drag. Shoal returns the last valid value and shows a warning.

## Evidence

On a private Wayland compositor with XWayland, RNNoise mono and ZamComp opened, displayed host adjustments, sent changes from pointer input and closed cleanly. The focused GUI test covers valid input, invalid values, unknown indices, malformed messages and read-only ports. Production Clippy passed.

Desktop review remains open. In ordinary use, check a small change against the generic inspector and reopen the editor to verify the saved value. The private window check did not exercise the running studio.
