# 009 · Sessions and live switching

24 December 2026 · R03, R08, R09 · Studio kit ready for desktop review

[Approved design](../design/sessions.md) · [Owner guide](../productionizing/owner.md#sessions-and-startup) · [UI conventions](../design/ui-conventions.md)

## What changed

The graph and rack workspaces share Session, View, Tools and Shoal menus. The current session button, Views and everyday patch controls remain visible. Ctrl+O opens a movable, resizable library. Selecting a row shows a read-only map of saved routing, with unavailable endpoints marked. Narrow windows use separate list and detail pages.

New sessions can open immediately. Duplicate, import and previous-save recovery select a separate copy. Export and duplicate use the saved revision. Switching offers to save or discard pending positions and views. Rename preserves the UUID, previous save, rack sidecars, local camera, meter choices and startup selection. Inactive sessions can move together to desktop Trash.

The library shows actions directly above the saved graph, wrapping on narrow windows. A compact warning names one session or counts the checked sessions. Cancel or Escape keeps the selection for review.

## Handover and limits

The service locks and validates the target and prepares muted workers against a second observation of the same PipeWire server. The outgoing session retains its workers and links until preparation and launcher publication succeed. Failure during preparation leaves it running. The old recovery marker is rearmed if publication fails. The service keeps its PID, control socket, canvas subscribers and shared device inventory. The GUI checks the reported session name and UUID.

Retiring the previous observer releases its own temporary links. A wire owned elsewhere that would lose a rack endpoint blocks switching with its link number. Independent external links remain in place. Normal reconciliation installs the new routes after handover. A missing application can return later. A switch can interrupt audio and does not guarantee every endpoint will be available. A later device loss or processor failure follows ordinary studio recovery.

## Evidence

- On private Wayland and PipeWire instances, checked keyboard and footer entry, selection, resizing, compact navigation, empty and unavailable previews, drag isolation, dirty-layout cancellation and saving before switching.
- The isolated storage test covers failed rename rollback, preserved identity and preferences, startup protection, writer locks, independent duplication and moving a session with its previous save to Trash.
- `python -B tests/owner/sessions.py` exercises the packaged engine on a private graph. It checks a stale target, a forced launcher publication failure after preparation, preservation of the original worker and links, live rename, switching back, restoration of a saved route, stable shared device and external wire serials, and clean stop.
- Production unit and network tests and Clippy passed. The installed daily service and its files were left alone. Real login supervision and the owner's studio remain for desktop review.
