# Desktop reference for the production transition · 22 December 2026

**Candidate `3f12888b` · Controlled trial ended with return to Carla.** No extended evaluation started. This records the [private candidate](owner-daily.md) on the owner's Hyprland desktop. Retain the preceding [trial](owner-desktop.md) and [D5 verdicts](../milestones/M3-D5.md).

## Demonstrated

- Chromium played immediately. Five initial stream instances, including overlapping short-lived nodes, each acquired stereo Null and Chrome connections. No manual Resume was required. The 39 studio connections retained their identities across the Discord checks.
- The stationary double-click worked. The live label, locked input and editable trim were clear. Temporary Master left trim to −20 dB and Cancel returned both channels to −7.58446 dB. The preview restriction can now retire.
- Save and close advanced revision 340 to 341 with 22 placed nodes and a Studio bookmark. Reattachment confirmed position and recall. All 49 link identities and five worker PIDs matched across snapshots. Each worker advanced 5,826,560 samples with no reported drops, discontinuities or late callbacks. The owner heard uninterrupted playback. The final working copy reached revision 348 with two bookmarks. Views was inaccessible in view mode and closed on Recall.

## Limits worth testing again

- **Omaview.** The client supplied the missing binary/name pair. Both client and node advertised numeric target 32 (Null) with no deliberate destination choice reported. Remember was refused. Temporary stereo to Desktop was audible. Seeking replaced object 207 from serial 80321 to 80342 in about 1.2 ms, then 80352 on a later seek. Position survived and only Null reconnected. This motivates explicit additive scope for remembered routes.
- **Discord.** The saved qpwgraph rules give different buses to numbered Chromium instances. The number depends on arrival order. During the Shoal exercise the air horn was audible, Chromium input targeted Discord Microphone and the trace showed no playback link to Discord Audio. The owner's speaker preference alone cannot establish the call path. No remote speaker, mixed remote recording or live transcript was verified.
- **Interruption.** Seven roughly one-second Chromium idle intervals occurred during the Carla reference. The additional Games and Chrome links appeared 43–250 ms after idle began. The owner heard Amiga audio continue. With Shoal and no qpwgraph, one existing Chromium stream went idle for 1,005 ms at 10:11:40 UTC. The owner again heard mute, louder playback and settling. No amplitude trace or causal attribution is available. This does not establish a fault in a particular application.

| Clarett capture at 48 kHz / 1,024 | ERR change | Interpretation |
| --- | --- | --- |
| Carla, 09:42:24–09:51:56 UTC | 54 → 56 | 600 running observations. Later pre-handover reading 57. |
| Shoal, 10:06:58–10:16:18 UTC | 57 → 57 | 600 running observations with different activities and duration. No comparative performance conclusion. |
| Later Omaview exercise, 10:41:19–20 UTC | 57 → 60 | Driver WAIT reached 74 ms near stream replacement. No reported worker drops or audible YouTube interruption. Cause and sample impact unresolved. Trial halted for review. |

Playback ERR remained zero in those checks. The counter samples do not prove continuous signal delivery.

## Rollback and evidence

Clean stop left all 16 original external links and no Shoal objects. After owner restart there were 45 active connections with zero duplicate port pairs. The six absent links relative to 51 before handover were a second browser stream's four links and two Discord meter links. Both wet stereo destinations were wired. The owner confirmed playback and Carla mic activity. Project, patchbay and sink configuration hashes matched. Null remained default at 100% but was muted after rollback and unmuted before. Confirm that difference with the owner before another trial. Leave levels and mute flags untouched.

Private evidence remains in `target/owner/trial-3f12888b-20261222T094205Z/`. Preserve the graph snapshots, `carla-before.txt`, `shoal-active.txt`, `ui.top`, event logs, before/after layout and seek inspections, `baseline-notes.txt` and rollback checks outside any cleanable build tree before migration. No hardware identifiers, recordings or personal session documents are required in Git.
