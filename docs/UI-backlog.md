# UI refinement backlog

## Daily use

Follow the [functional roadmap](roadmap.md) for larger deliveries. [Add and Replace](destination-decisions.md) are installed. Track pointer-driven redraw cost and incremental meter CPU alongside ordinary UI work. The owner has installed the consolidated refinements, mixed-selection Delete, optional external confirmation and footer fix. Retain the checks below for ordinary desktop observations. No new pressure campaign is planned.

## Production priorities · 22 December 2026

The [owner transition](productionizing/README.md) records the original delivery plan. Keep the original verification cases below as regression criteria. [Desktop evidence](reports/owner-transition-baseline.md) distinguishes demonstrated fixes from unfinished work.

### Accepted and retained

- Stationary rack double-click, stable graph under the first click and clear live status. Preserve friendly display labels and full diagnostic IDs.
- Layout Save and close, position restoration, bookmark persistence and recall, GUI reattachment without interruption. Save layout includes positions and all named views. The camera restores independently.
- Immediate stereo restoration for overlapping default browser streams, additive Null links, explicit one-time patching, and temporary trim cancellation. Clear locked-control feedback was demonstrated in the preview. Retire the restrictions themselves.
- Keep the private demonstration of two paused channels immediately accessible above 39 healthy routes. The latest desktop run had no such pause to test. Retain desktop recovery verification.

### P0 · Required for everyday operation

[Installed candidate evidence](reports/installed.md) includes live input editing, repeated view-only recall without dismissal, saved scope and paused-channel recovery. Retain the cases below for owner verification. P1 session selection and transfer are available from the installed CLI. The [daily replacement](reports/transparent-recovery.md) adds desktop file dialogs, session copies, graph stacking and inspector changes. Verify the desktop integration and accelerated rendering during ordinary use. The historical D4 pressure exercise below is deferred.

- Replace owner terminology and gates with normal start, attach, editing and recovery. Create from name/preset, open directly and expose advanced ports on demand. Preserve full live editing safeguards and distinguish applied, pending and failed edits.
- In view mode open any rack, inspect processors and wires, pan, zoom, expand nested racks and recall saved views. Keep Views accessible in both modes and open through successive recalls until Escape or Close. Verify two views with unchanged document revision, worker identities and links.
- Offer explicit remembered scope for declared destinations, one-time patching and visible match counts. Show live, waiting, paused, divergent and faulted paths with ownership and direct recovery actions. Recheck partial stereo, resume versus forget and targeted player recreation.

### P1 · Configuration and document workflow

Deliver default session selection, overrides, trustworthy backups, recovery, accessible session operations and clear layout persistence with the candidate. New and Save As create independent documents with distinct session UUIDs. Open or Import validates and previews before changing the running studio. Export identifies the saved revision. Save, Discard and Cancel affect draft layout and views independently of already committed routing and processing.

Complete the desktop Open/Save dialogs, direct absolute paths, presentation, shortcuts and focus checks in the consolidated refinement delivery alongside initial evaluation. Keep a usable, tested local file workflow in the candidate. Data loss, inaccessible recovery or an inability to select a studio blocks owner use.

### P2 · Consolidated graph and presentation refinement

Deliver with the remaining P1 dialog work during evaluation. Verify stacking and hit testing, inspector copy, friendly editable display names with immutable IDs, ownership indicators, text scaling, toolbar and inspector consistency, and the accelerated meter/redraw workload below. Include the reported missing direction/reorder glyphs and vertical alignment in Sends and rack boundaries. Do not gate initial owner use on polish.

### Implemented · Peripheral positions awaiting desktop confirmation

Revision 523 saved the studio layout but reported seven temporary positions (HDMI, BLE MIDI, Dummy-Driver, Freewheel-Driver, HD60 X video and audio, Midi-Bridge). The layout now saves unique peripheral matches separately from routing selectors. Private tests cover reconnect, reordered IDs, duplicate devices, named view retention, undo and service restart. The canvas now omits the portless PipeWire timing nodes Dummy-Driver and Freewheel-Driver from layout and Fit all. On the desktop move the five remaining cards, save with Ctrl+S, close and reopen the GUI, then check the positions and Fit all. Indistinguishable cards should be placed automatically with skipped edits listed in Diagnostics and no repeated save prompt.

## Original verification cases · M2 Slice B

| Defect | Review and verification |
| --- | --- |
| Desktop file selection | Replace the custom egui browser with genuine Linux desktop Open and Save dialogs. Verify Wayland integration, cancellation, focus return, file filters and overwrite protection on Hyprland. |
| Manual path submission | A pasted or typed absolute filename must work directly with Enter and the action button, without traversing directories. Test spaces, missing files, invalid input and existing export targets. |
| Session workflow | Review document operations together, including dialog sizing, visual hierarchy, focus, validation, keyboard use and usability at desktop resolution and scale. Recheck the reported flash. |
| Canvas stacking | Moving a selected node over another must raise its highlighted connections with it. Use the same visible stacking and occlusion rules for rendering, hit tests, clicks and marquee selection. Test covered pins, crossing wires and mixed selections. |

## Deferred at M2 acceptance

19 December 2026 · Original M2 acceptance cases. Apply the priorities above.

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

[Trial findings and recovery evidence](reports/owner-desktop.md). All six items have [candidate changes and private checks](reports/owner-daily.md). The table preserves the original trial checks. See the accepted results and remaining work above.

| Item | Review and verification |
| --- | --- |
| Rack double-click (owner trial) | The first click opens the inspector and shifts the graph. The second click can land on the background and clear selection. Verify that a stationary double-click opens the intended rack with the inspector initially closed or open, across zoom levels and window sizes. |
| Save and close (owner trial) | The dialog flashes and returns. The preview service rejects layout saves. Explain unavailable actions before submission and keep any save error visible in the dialog. Verify allowed saves persist positions and bookmarks across reopening, and that closing leaves managed audio and routing intact. |
| Routes requiring attention | With 39 healthy studio routes and two paused browser channels, open directly on the exceptions. Collapse healthy rows, group stereo with per-channel details, use friendly names and show matched stream counts. Explain what happened and put Resume beside the affected routes. Verify a missing channel remains visible and distinguish Resume from Forget. |
| Edit permissions | Distinguish window edit access from active preview restrictions. Explain unavailable controls before accepting a proposal. Test input gain, output trim, mute, layout saving and pinned routes in view and edit modes. Keep service enforcement authoritative. |
| Application patching | Explain when a connection can be made temporarily but cannot be remembered. Offer a clear one-time action without silently changing persistence. Show which live streams a remembered route matches and any existing external destinations. Check a player missing application identity and simultaneous browser streams. |
| Live status labels | The desktop rack displayed “Private PipeWire” and “Private processing permitted”. Distinguish live owner hardware from isolated diagnostics and offline signals. Show the effective processing and edit state consistently across rack views. |
