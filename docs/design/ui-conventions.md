# Shoal interaction conventions

Use this guide when changing the desktop UI, including changes by coding assistants. Keep it current when an interaction decision changes. See [Devices](../virtual-audio.md) and the [owner guide](../productionizing/owner.md) for user workflows.

## Navigation

Keep Session, View, Tools and Shoal available from the graph and rack workspaces. Session manages documents and layout saves. View includes named camera views and monitoring. Tools holds diagnostics and service recovery. Shoal contains global preferences. Retain direct access to frequent controls. Keep selection separate from activation. Indicate running and startup choices independently.

## Choose a surface

| User intent | Surface | Behaviour |
| --- | --- | --- |
| Inspect or adjust the selected card, wire or port | Right-hand Inspector | Follow selection. Put familiar names first, use aligned key/value rows and collapse technical details. |
| Compare or manage a collection | Movable, resizable window inside Shoal | Preserve canvas size, zoom, selection and the Inspector when opening. Use tabs for related inventories and tables for repeated fields. |
| Monitor while patching | Independent floating window | Keep graph interaction available outside the window. Release optional monitoring when closed. |
| Act on a particular item | Row control or More menu | Show frequent actions directly on rows when space permits. Put identifiers in details or tooltips and use More for occasional group actions. Label destructive actions explicitly. |
| Review consequences or follow several steps | Dedicated view in the originating window | Keep the target, scope, consequences and cancellation clear. Reserve a blocking modal for decisions that must finish before other work can proceed. |
| Choose a file on disk | Desktop file chooser | Open directly from the initiating action, then return to Shoal for validation and confirmation. |

Left-align names under the column heading. Share extra width across columns as the window grows. Keep a readable minimum and allow horizontal scrolling in compact windows. Check the rendered text positions after widening and shrinking.

Use the same navigation in View and Edit. Gate changes at the point of action. Let a user locate a live item by its displayed name. Selecting it deliberately focuses the graph and can close the management window. Keep internal names available for disambiguation and full paths accessible even when truncated. Use words alongside colours for state.

A floating window must intercept clicks, drags, scrolling and cable releases over it. Register new graph windows with the input guard in `src/gui/canvas.rs`. Respect text entry, focus, Escape and close. Cancelling a draft discards only that draft. Closing a window cannot undo a submitted service operation. Keep long lists scrollable and primary actions reachable at small sizes.

## Inspector help

Use the Mixer help footer as the shared pattern for contextual shortcuts and gestures throughout Shoal. Group relevant hints below a divider at the bottom of the Inspector. Keep the gesture or key on the left and its action on the right. Use a short title such as **Mixer help** and allow **Hide** and **Show** without moving the main workspace.

Use `navigation::inspector_help` before laying out the Inspector scroll area. The footer reserves its own space and scrolls independently in short windows. Keep warnings, permissions and feedback beside the affected control. Avoid repeating the same hints in toolbars and beneath the canvas.

## Files and library objects

Use the shared `src/gui/files.rs` Browser for new file workflows. Keep chooser handling out of the engine and audio threads. Use an asynchronous desktop Open or Save dialog, an action-specific title, a type filter and All files. Offer Browse and an editable absolute path when the chooser is cancelled or unavailable. Keep paths with spaces intact, pass arguments without a shell and restore focus on return. Closing the parent dismisses the outstanding chooser.

| Action | Selection | Commit |
| --- | --- | --- |
| Open or preview a library session | Existing library name | Review before switching. A live studio keeps running during preview. |
| Save layout | Current session | Save positions and named views. |
| Duplicate | New name in the Shoal library | Copy the saved revision with a new identity. Explain any excluded layout edits. Offer Export for an arbitrary file location. |
| Export | Desktop Save dialog with a suggested JSON filename | Confirm the saved revision and destination. Exclude pending layout changes and protect existing files. |
| Import session | Desktop Open dialog for JSON | Validate and preview, then create a separately named copy. |
| Import devices | Desktop Open dialog for PipeWire configuration | Select definitions, stage inactive copies, then explicitly review activation by source file. |

Remember the last chosen session folder for the current GUI lifetime. Start device imports in the PipeWire configuration directory when available. Never require a particular filename. A chooser returns a path only. Cancel, failure, preview and selection changes must leave files and live audio untouched. Invalidate stale previews and recheck the source and destination before committing. Explain conflicts beside the affected entry and show the scope of grouped actions, including anything left behind.

## Review a change

Check keyboard and pointer entry, cancellation, missing chooser, paths with spaces, existing destinations and a changed source. For graph windows check narrow and wide layouts, long labels, disabled edits and clicks through to the canvas. Use focused regressions and ordinary desktop feedback. Record any outstanding behaviour in the [backlog](../roadmap.md).
