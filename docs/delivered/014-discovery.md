# 014 · Discovery headroom

30 December 2026 · R05, R08, R12 · [Design and measurements](../design/discovery-headroom.md)

**Stage 1 discovery accepted on desktop.** Following installation of seven additional Arturia plugins through ASC and yabridge, the owner confirmed all seven appeared. Shoal reported 74 libraries, 74 plugins and 1.46 MiB of metadata (9.1%). Rescanning was nearly instantaneous with uninterrupted audio.

## Follow-up · Bridged VST3 worker startup

**JUN-6 V watchdog correction accepted on desktop.** The owner confirmed instrument playback, native preset changes and parameter editing. The live service reported Keys quarantined by the control watchdog. Its saved session already contained Jun-6 V. The earlier rejected two-instrument edit remained in the GUI's local error history. The rack header now includes the actual worker fault and successful operations demote earlier errors to a history link.

The original kit saved the single-plugin edit in 1.58 s in isolation, then quarantined the worker about 583 ms after the reply. The 600 ms heartbeat deadline runs from the previous heartbeat. Jun-6 V has 274 ports, below the former threshold of more than 1,024. The resolved yabridge Windows module link now qualifies VST3 processors for the same bounded lifecycle allowances as large banks, including retirement. This hint grants no loading authority. Fingerprinting, validation, 2 MiB aggregate capacity and steady-state watchdogs are unchanged.

## Private checks

Staged service, private PipeWire, isolated Xvfb and disposable Wine overlay. Each installed plugin was inserted alone into a modular rack, acknowledged by the worker, driven by MIDI notes or synthetic stereo input, then removed. The worker remained bound with the same PID and acknowledged the empty graph. Times are individual observations from the insertion reply to worker receipt, excluding verification and save. Peaks are linear rack output levels. These checks establish signal flow, not preset fidelity or editor compatibility.

| Plugin | Ports | Receipt ms | Peak |
|---|---:|---:|---:|
| Jun-6 V | 274 | 651 | 0.051 |
| Mini V4 | 675 | 766 | 0.112 |
| Piano V3 | 196 | 778 | 0.083 |
| CS-80 V4 | 824 | 859 | 0.075 |
| DX7 V | 1,166 | 1,008 | 0.060 |
| Pigments | 2,475 | 3,444 | 0.128 |
| Chorus JUN-6 | 107 | 467 | 0.277 |
| Rev PLATE-140 | 114 | 523 | 0.277 |

An isolated service restart with a copy of the saved Jun-6 V processor reached bound and acknowledged in 978 ms. Stopping that private worker with SIGSTOP after startup produced Control watchdog in 586 ms.

## Structural edits after native patch changes

**Owner accepted live structural editing after desktop testing.**

A verified program can be newer than the worker’s graph description. While live patching owns the instrument, ordinary control updates are suppressed to protect that program. Sending a new graph without reconciling both copies could recreate the instrument or replay old controls.

Shoal holds one graph request for up to 15 seconds while normal verification runs. The rack header shows the wait. A failed verification, different program, replaced worker or expired request cancels the graph edit. Pending patch recovery remains independent. Acknowledged scalar changes to the same program follow verification into the retained processor.

The worker checks the program and edit revisions, closes the native view if open and checks again for late changes. The audio thread adopts the sounding values as its comparison baseline. Both graph descriptions now refer to the verified state. Normal graph validation, disposable preparation and the existing audio block swap follow. During this handoff the inspector shows **Reopening…**. If Shoal cannot confirm the transition within 20 seconds, check the rack and reopen the editor from the inspector. Multi-processor racks use synchronous program saves. Returning to one eligible instrument restores live patch support on its next native program change.

### Private acceptance checks

Using a private PipeWire server, isolated Xvfb and a disposable Wine overlay, select a Jun-6 V preset in its native editor. Change volume in Shoal and insert Chorus JUN-6 during verification. Add Rev PLATE-140, swap the stereo return cables, then remove the effects in reverse order. Check the worker identity, external MIDI and audio links, and exact saved instrument state and controls after every swap. Repeat with one held MIDI note. Reopen the native editor, select a second preset and verify that live capture resumes. Reject an invalid return cable and check the working graph. Restart the private service from the verified session.

Both runs passed with the same worker PID through all five swaps and both external links present afterwards. Chorus insertion returned in 1.97 s with verification pending and 1.45 s after verification, excluding worker application. The volume value of 0.63 and saved instrument streams survived every swap. With one sustained note and no retrigger, sampled peaks were 0.155 before insertion and 0.218, 0.242, 0.211, 0.245 and 0.155 after successive swaps. These samples check continuity of the voice but cannot exclude short glitches. The invalid cable left the document and worker intact. Both private restarts reached bound in about 0.97 s. Existing worker crash and quarantine policies still apply.

## Concurrent native editors

**Owner accepted multiple native editors after desktop testing.**

Open an editor from each processor’s inspector. **Show** asks the window manager to raise an existing window. **Close native editor** affects just that processor. Editors remain active on the system graph and while visiting other racks. Close them before switching to View mode. Closing Shoal requests editor closure and drains queued changes while the service keeps running.

The GUI tracks each rack and processor independently. Each editor keeps its own helper, socket, capture, queued changes and error status. Shoal polls all sockets during saves and rotates submissions through the existing revision-checked service queue. A slow transaction can delay another save. Ordinary navigation does not end the editor connection.

Retained instances normally keep their windows. This includes freshly prepared effects in idle racks awaiting their first audio callback. During live patch handoff only the owning editor detaches for the final gesture check. A distinct handoff message lets Shoal reopen it from the current controls once ownership and graph preparation clear. The window manager may place it differently. Closing a window, removing its processor or rack, or losing the worker cancels the reopen. Service identity, worker generation and processor checks prevent an old window from targeting a replacement.

### Isolated desktop checks

A GUI test driver exercised navigation and service dispatch under private Xvfb and PipeWire with a disposable Wine overlay. It opened the real editors directly and drove their controls with pointer events.

- Changed a Jun-6 V program and inserted Chorus JUN-6 and Rev PLATE-140. Jun-6 V reopened after handoff. With all three windows open on the system graph, six alternating gestures changed only the intended volume, mix or blend parameter each time.
- Closed all editors and checked that the private service remained bound. Restarted the service and reopened all three. Each edited control region matched its pre-restart image and differed from its initial position.
- Opened ZamComp VST3 in a second rack. Adjusted Jun-6 V, Rev PLATE-140 and ZamComp from the system graph. Removing Rev PLATE-140 left all three other window IDs intact. Repeated with ZamComp disconnected to exercise its first edit before audio processing.
- Regression tests cover independent refusal handling, queue rotation, processor removal and rejecting late gestures from retired workers.
