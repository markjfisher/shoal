# Sessions redesign

Proposal for review · [Interaction conventions](ui-conventions.md) · [Roadmap](../roadmap.md)

## One place to choose a studio

Open **Sessions…** from the current session name, the Session menu or Ctrl+O, including inside a rack. Use a movable, resizable window like Devices. Preserve the live canvas, selection, Inspector and zoom. The library remains usable in View mode. Offer entry to Edit when needed for an action.

Illustrative layout with a test session selected. Counts are examples.

```text
 Sessions                                                          ×
 [New session…] [Import…]                      [Find a session       ]

 Name             Status              │ s2
 studio           Running · Startup   │ 2 racks    4 routes    1 view
 s1-recovered                         │
 s2             ‹ selected            │ Saved routing
 session                              │
                                      │ Mic ── Voice ── Recording
                                      │
                                      │ 1 device unavailable   [Details]
                                      │ [Duplicate…] [Export…] [More ▾]
 ────────────────────────────────────────────────────────────────────
 Running now   studio                           [Switch to s2…]
```

Use one scrolling list that fills the available height. Show a scrollbar only on overflow. Let the preview grow with the window. At compact widths use a list and a details page with Back. Keep the primary action in reach. Selecting a row never changes audio. Selecting the running row offers **Return to graph**.

Remove the separate Preview command. Show the selected session’s saved graph automatically, with rack names, routes, saved positions where available and clearly marked unavailable endpoints. Distinguish saved intent from current device availability. Avoid live meters or loading plugins. Show an empty state for a blank studio. Keep technical resolution details behind **Details**. Refresh availability without losing the selection on unrelated live graph changes.

## Actions and consequences

- **New session…** asks for a name. Prefer **Create and switch** with **Create only** alongside. Explain that an empty session has no saved racks or routes and audio may go silent. A creation failure leaves the running session alone.
- **Duplicate…** replaces Save As for library copies. Select the independent copy after saving it. Import and **Restore previous save as copy…** work the same way. Export writes the saved revision. Use the shared desktop chooser for import and export.
- **Switch to …** validates the target before interrupting audio. Show the outgoing and incoming names, important routing changes and any unavailable requirements. Offer **Save layout**, **Discard layout changes** or **Cancel** only for a dirty layout. Combine the interruption warning and final action in one review. No terminal instructions.
- Keep **Use at startup** separate and explicit. Switching alone leaves the startup preference intact. Show both labels even when they refer to different sessions.
- **Move to Trash…** supports one or several inactive sessions. Name the affected sessions and include their previous saves in the review. Protect the running session, the startup session and sessions open elsewhere. Recheck identity and locks before moving anything. Keep shared devices, presets and exported files intact. If Trash is unavailable, explain the failure and leave the files in place.
- Put previous saves in the selected session’s More menu. Keep service recovery near service status and show problems where they arise. Link to Diagnostics for technical detail.

## Navigation and persistence

Use a compact menu row available in the graph and rack workspaces. **Session** owns library actions and Save layout. **View** owns named views, Inspector, Devices and Performance. **Tools** owns Diagnostics and service recovery. **Shoal → Preferences** owns interface scale, visibility, meter behaviour and external disconnect confirmation. Keep frequent patching controls and live status directly visible.

Keep existing storage boundaries. Session documents own racks, routing, positions and named views. Camera state is local. The GUI stores global preferences and per-session card meter choices in `interface.json`. Persist interface scale alongside the other global preferences. The startup selection belongs in `config.toml`. Opening an older session should require no rewrite.

## Switching contract for implementation

The current attached GUI only creates files and previews restore information. Its suggested CLI restart is rejected under systemd. Implement a service-owned switch that works with the existing supervisor and manual launches, including a one-time target distinct from the startup default. Validate and recheck the saved revision, retain supervision, reconnect the GUI and confirm the active session identity before showing success. If activation fails after stopping the old studio, attempt to restore it and report the actual running state. Keep the new copy if creation succeeded. Closing the window cannot cancel an already submitted switch.

Review with a running studio and an inactive test session. Check selection without audio changes, empty and missing-device previews, dirty-layout cancellation, failed activation, switching back, startup persistence and recoverable cleanup. Check compact and wide windows, keyboard use and pointer isolation from the graph.
