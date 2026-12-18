# UI refinement backlog

Deferred at M2 Slice B functional acceptance, 18 December 2026. Schedule a consolidated UI milestone separately from routing service delivery.

| Defect | Review and verification |
| --- | --- |
| Desktop file selection | Replace the custom egui browser with genuine Linux desktop Open and Save dialogs. Verify Wayland integration, cancellation, focus return, file filters and overwrite protection on Hyprland. |
| Manual path submission | A pasted or typed absolute filename must work directly with Enter and the action button, without traversing directories. Test spaces, missing files, invalid input and existing export targets. |
| Session workflow | Review document operations together, including dialog sizing, visual hierarchy, focus, validation, keyboard use and usability at desktop resolution and scale. Recheck the reported flash. |
| Canvas stacking | Moving a selected node over another must raise its highlighted connections with it. Use the same visible stacking and occlusion rules for rendering, hit tests, clicks and marquee selection. Test covered pins, crossing wires and mixed selections. |
