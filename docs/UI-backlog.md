# UI refinement backlog

Deferred at M2 Slice B functional acceptance, 18 December 2026. Schedule a consolidated UI milestone separately from routing service delivery.

| Defect | Review and verification |
| --- | --- |
| Desktop file selection | Replace the custom egui browser with genuine Linux desktop Open and Save dialogs. Verify Wayland integration, cancellation, focus return, file filters and overwrite protection on Hyprland. |
| Manual path submission | A pasted or typed absolute filename must work directly with Enter and the action button, without traversing directories. Test spaces, missing files, invalid input and existing export targets. |
| Session workflow | Review document operations together, including dialog sizing, visual hierarchy, focus, validation, keyboard use and usability at desktop resolution and scale. Recheck the reported flash. |
| Canvas stacking | Moving a selected node over another must raise its highlighted connections with it. Use the same visible stacking and occlusion rules for rendering, hit tests, clicks and marquee selection. Test covered pins, crossing wires and mixed selections. |

## Deferred at M2 acceptance

19 December 2026 · The owner accepted M2. Keep these six items in the consolidated UI review, outside M3.

| Item | Review and verification |
| --- | --- |
| Inspector text | Still reproduced during D1 Hyprland review. Inspector text cannot be selected and copied with Ctrl+C. Allow selection and copying of labels, values and raw identifiers. Verify Ctrl+C and context-menu copy without changing canvas selection. |
| Layout and named view persistence | Make it clear when a view exists only in the draft, which action persists it and what Save layout includes. Verify save, discard and reopening. |
| Named view recall | Keep the views management panel open after recall so the owner can compare several views without reopening it. Preserve explicit dismissal. |
| Unsaved changes | Use familiar desktop presentation and action placement for Save, Discard and Cancel. Verify keyboard focus, Escape and safe cancellation on close. |
| Connection status | Make the live owner and the presence or absence of saved routing intent readily discoverable. Include external matches satisfying saved routes and protected links. |
| Saved routing panel | Review presentation, grouping, terminology and action labels for preview, active management, edit access, paused, missing and divergent routes. Check that the effects of Resume, Forget and disconnect are clear. |
| Rack UI | Show friendly port labels and allow editable display names without changing durable endpoint keys. Keep the full machine identifiers visible in the inspector, including when canvas labels are clipped. |

## Active studio workflow · D3a acceptance

Review routine rack creation, configuration and operation from the perspective of working directly with audio components. Compare the steps in an already active, authorised studio with importing a session, restoring saved routes and recovering a failed worker. Keep explicit authority, activation review, identity checks, safety inhibition and recovery decisions wherever needed. Identify repeated lifecycle steps and service terminology that can be removed from ordinary interaction without hiding faults or granting permission. This is a future UX review. D3b leaves the lifecycle unchanged.

## Hardware-accelerated meter performance · D3c and D4 acceptance

Repeat the [D4 pressure workload](reports/M3-D4.md#pressure-and-recovery) on the owner's Hyprland desktop using verified hardware acceleration and a release diagnostic build. The headless software-rendered debug GUI used 296.04% of one CPU core under automated edits and 95.47% with meters updating without gestures. The idle graph used 0% in a separate five-second sample. These are observations, not desktop budgets.

Compare idle graph, visible and hidden meters, and 30 seconds of edits with a stalled viewer in the isolated offline studio. Record renderer, resolution, scale, repaint frequency, CPU/GPU usage, RSS, input latency and meter freshness. Verify no idle repaint loop after leaving the mixer. Retain the D4 recovery bounds and assess whether redraw costs warrant changes before tuning.

## Controlled desktop trial · 21 December 2026

[Trial findings and recovery evidence](reports/owner-desktop.md). All six items have [candidate changes and private checks](reports/owner-daily.md). Keep these verification steps open for the authorised desktop retrial. The service still limits processing edits to output attenuation and mute.

| Item | Review and verification |
| --- | --- |
| Rack double-click (owner trial) | The first click opens the inspector and shifts the graph. The second click can land on the background and clear selection. Verify that a stationary double-click opens the intended rack with the inspector initially closed or open, across zoom levels and window sizes. |
| Save and close (owner trial) | The dialog flashes and returns. The preview service rejects layout saves. Explain unavailable actions before submission and keep any save error visible in the dialog. Verify allowed saves persist positions and bookmarks across reopening, and that closing leaves managed audio and routing intact. |
| Routes requiring attention | With 39 healthy studio routes and two paused browser channels, open directly on the exceptions. Collapse healthy rows, group stereo with per-channel details, use friendly names and show matched stream counts. Explain what happened and put Resume beside the affected routes. Verify a missing channel remains visible and distinguish Resume from Forget. |
| Edit permissions | Distinguish window edit access from active preview restrictions. Explain unavailable controls before accepting a proposal. Test input gain, output trim, mute, layout saving and pinned routes in view and edit modes. Keep service enforcement authoritative. |
| Application patching | Explain when a connection can be made temporarily but cannot be remembered. Offer a clear one-time action without silently changing persistence. Show which live streams a remembered route matches and any existing external destinations. Check a player missing application identity and simultaneous browser streams. |
| Live status labels | The desktop rack displayed “Private PipeWire” and “Private processing permitted”. Distinguish live owner hardware from isolated diagnostics and offline signals. Show the effective processing and edit state consistently across rack views. |
