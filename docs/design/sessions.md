# Sessions redesign

[Delivered for desktop review](../delivered/009-sessions.md) · [Interaction conventions](ui-conventions.md) · [Roadmap](../roadmap.md)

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
- **Rename…** preserves session identity, previous saves, camera and meter preferences. Update the startup selection if it points to the old name.
- Keep **Use at startup** separate and explicit. Switching alone leaves the startup preference intact. Show both labels even when they refer to different sessions.
- **Move to Trash…** supports one or several inactive sessions. Use a compact warning modal naming a single session or giving the selected count. Mention previous saves and unaffected shared items below the question. Protect the running session, the startup session and sessions open elsewhere. Recheck identity and locks before moving anything. Keep shared devices, presets and exported files intact. If Trash is unavailable, explain the failure and leave the files in place.
- Show Restore previous alongside the other actions above the saved graph. Keep service recovery near service status and show problems where they arise. Link to Diagnostics for technical detail.

## Navigation and persistence

Use a compact menu row available in the graph and rack workspaces. **Session** owns library actions and Save layout. **View** owns named views, Inspector, Devices and Performance. **Tools** owns Diagnostics and service recovery. **Shoal → Preferences** owns interface scale, visibility, meter behaviour and external disconnect confirmation. Keep frequent patching controls and live status directly visible.

Keep existing storage boundaries. Session documents own racks, routing, positions and named views. Camera state is local. The GUI stores global preferences and per-session card meter choices in `interface.json`. Persist interface scale alongside the other global preferences. The startup selection belongs in `config.toml`. Opening an older session should require no rewrite.

## Switching contract for implementation

The service prepares the target before retiring the current session. If preparation or publication fails, retain the outgoing studio. Keep one-time switching independent of the startup default. Confirm the new identity on the live subscription. Preserve external links and shared devices. Refuse to remove a rack that an external wire still needs. See the [handover details and checks](../delivered/009-sessions.md#handover-and-limits).
