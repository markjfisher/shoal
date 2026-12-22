# Shoal roadmap · 22 December 2026

Shoal is in daily owner use. **Add and Replace** are installed. The inspector changes are installed. Direct replacement for fixed application outputs awaits owner review. Continue to use the studio normally and address observed defects as they arise. No timed trial, artificial qualification campaign or automatic service enablement is scheduled.

## Installed baseline

The previous payload `d551303220f14291` matches the production build at `68d3bc61`. A read-only snapshot showed revision 484, all five racks rendering at 48 kHz / 1,024 frames, 41 of 45 saved routes satisfied and four waiting for absent players. The desktop default was Null Audio. WoW had two active WirePlumber links to Null and two active Shoal links to Games. There was no declared or metadata target on that stream. This is successful additive routing.

The [charter](../PROJECT.md#3-product-requirements) defines requirements. The [installed checks](reports/installed.md), [daily review](reports/installed-daily.md) and [recovery changes](reports/transparent-recovery.md) distinguish desktop observations from private evidence. This sequence supersedes the initial ordering for owner development. Public D5 and historical failures remain open.

The owner installed `ea6f6a3228ea9f59` from `036ac102`. WoW now uses Games Audio as its primary destination. After relaunch a fresh stream had exactly two active WirePlumber links to Games and none to Null. The desktop default remained Null. The owner confirmed the node position. Session revision stayed at 486 across relaunch.

## Choose a destination or add a send

Keep dragging from an application to a sink. Place **Add | Replace** beside **Remember** in the edit toolbar. Choose before dragging and show the effect in the drag preview. Default to **Add**. No new prompt on ordinary Add. In the review build, choose **Make primary destination** on an additional Games wire or **Make Games Audio primary** on the current Null wire. Once Games is primary the inspector shows its status and **Use system default**. The confirmation names the application and primary destination, lists the outputs to keep, connect or disconnect, and explains any shared scope.

| Choice | Example preview | Effect |
| --- | --- | --- |
| **Add** | Keep Null Audio + send to Games Audio | Existing behaviour. Individual ports, stereo pairing and multiple simultaneous sends work as today. |
| **Replace** | Move World of Warcraft from Null Audio to Games Audio · keep other sends | Make the chosen output primary for the entire stream. Show the whole channel map before applying. Never interpret this as disconnect all. |

Replace is a whole-stream operation for a compatible playback sink. Keep Add for a single channel, rack port, capture source or incompatible map. A remembered choice applies independently to matching default streams, including later arrivals. One primary destination per matching scope can coexist with many sends. Replacing an existing primary shows the old and new names. A second gesture starts in Add again.

- **Existing sessions** keep their Add rules, including the explicit Null exception for Omaview. No migration. Shoal stores sends in the session. WirePlumber stores shared desktop preferences separately. A fixed stream can instead use its saved Shoal routes. Only that choice travels with the session.
- **Explicit choices win.** A deliberate Replace can override the selected application's current declaration. The review includes other live default streams sharing its key. Siblings with their own targets keep them. WirePlumber restores later default streams and skips fresh declarations. A fixed stream can remember a replacement for a specific declared sink. Other declared sinks remain outside that approval.
- **Remember off** offers Add once. Replace is disabled because the desktop can save the move. The confirmation shows the affected outputs and explains shared scope when applicable. Accepting the key can affect other applications, sessions and future launches.
- **Use system default** clears the shared desktop preference and moves the selected live stream to the current default. Select a playback wire or inspect the stream with Remember enabled. The action needs an observable current metadata target. Deleting a wire remains an independent graph edit.

### WirePlumber findings and implementation constraints

The [upstream settings reference](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration/settings.html) and [linking policy](https://pipewire.pages.freedesktop.org/wireplumber/policies/linking.html) describe stream moves. Local evidence comes from WirePlumber **0.5.19**, its installed Lua under `/usr/share/wireplumber/scripts`, `wpctl settings`, `pw-metadata -n default`, `pw-dump` and a read of stream state. No metadata writes, target changes or server restarts were performed.

1. **Observe first.** Shoal reads node properties in `src/observe.rs`. Preserve the distinction between `target.object` and legacy `node.target` and observe per-stream keys on the **default metadata object** as well. In `linking/find-defined-target.lua`, runtime metadata can override node properties. Respect both sources before acting. Observe metadata changes and stream retirement in the existing graph lifecycle. Never infer the primary merely from a cable to Null.
2. **Ask policy to move its peer.** Here `linking.allow-moving-streams`, `linking.follow-default-target` and `node.stream.restore-target` are enabled. The request sets the stream node ID's `target.object` metadata to the current sink **object serial** as `Spa:Id`. Legacy metadata `target.node` refers to a node ID. Never persist either number as identity or write `default.audio.sink`. The installed `linking/rescan.lua` schedules a rescan and `linking/prepare-link.lua` can replace the policy peer. Respect move/reconnect restrictions, permissions, feedback checks and missing or ambiguous endpoints.
3. **Account for restoration.** In `node/state-stream.lua`, the store hook resolves the serial to a sink name. On arrival the restore hook looks up that name and writes the current serial when no target was declared. The key uses media class and the first available application ID, application name, media name or node name, with a shared notification exception. WoW's local entry uses application name and currently has no target. Shoal additionally distinguishes the executable and stream. A shared WirePlumber key can affect other streams, later launches and even other sessions. A name accepted for live linking need not work for storage. Clearing metadata can also change stored state.
4. **Shared scope.** The owner can accept the displayed desktop key even when it covers more streams than the Shoal selector. WoW can therefore use its application name. The key follows the installed policy scripts and observed node properties. Custom policy rules can change storage behaviour. Confirmation establishes the current graph, and actual restoration must be observed on launch.
5. **Handoff.** The service checks the reviewed graph and pauses only converted rules before releasing the corresponding owned wires. It rechecks the stream, target and remaining wires, then requests the policy move once. It removes converted rules after observing the metadata, one active or paused wire per channel, the old peer gone and other sends intact. A stale request before the write can restore Add. An uncertain move retains affected rules for review. External sends are never deleted. An ambiguous handoff or a shared saved rule with other attached streams outside the move can require separate review.
6. **Fixed application outputs.** For a non-exclusive stream with `node.dont-reconnect` and an identifiable declared sink, use the same Replace gesture. Schema 7 marks the existing scoped routes for replacement. Keep their keys and use the ordinary application planner for missing channels. Verify the complete destination before releasing the original policy links by exact token and serial. Recheck the destination between releases. A new incarnation gets one attempt. A later reconnect on that incarnation stays visible and does not start a removal loop. Restore returns the saved routes to Add.

**Omaview feasibility, 22 December.** On installed revision 487, removing the two Null wires made the existing Add rules withdraw Desktop. Reconnecting Desktop alone restored audible playback. Null stayed absent for the next 30 seconds. Seeking reused node 253 with a new serial (86110 to 86253). WirePlumber supplied a new Null pair and the installed Shoal restored Desktop. This is desktop evidence for feasibility. The new replacement path still awaits owner use.

**Private evidence.** `tests/production/destination` uses a separate PipeWire socket, isolated home, virtual sinks and the WirePlumber policy profile. It exercises two concurrent streams, conversion of four saved live wires, a separate send, stale review refusal, restart restoration, explicit targeting and deliberate override, Use system default, and an independent desktop move. It also checks fixed-stream promotion, recreation without revision churn, retained sends, reversal, destination-first creation and a returning pair. No desktop installation or hardware activation is part of this test.

**Owner acceptance during normal use.** WoW launches with Games as primary, without a duplicate Games pair or a recreated Null send after convergence. An intentional second send survives. A fresh unassigned player stays on Null. Omaview reaches both Null and Desktop on Add, then Desktop alone after Replace and a seek. Restore brings back both. Browser and explicitly targeted call audio stay separate. Check restart, Use system default and a manual destination change when convenient. If policy cannot provide those semantics, report that limitation before offering Replace.

## Remaining requirements and order

| Charter | Installed capability and evidence | Remaining work |
| --- | --- | --- |
| R01–R03 · graph and routing | Live graph, graphical stereo and individual wiring, mixed-owner Delete, saved matching and independent stream restoration. | Check the revised inspector during ordinary use. Observe real device return when it occurs. MIDI is visible. MIDI routing remains later work. |
| R04 · DSP | Five live racks, stereo mapping, gain, mute, mixing, bypass and meters. Floating-point headroom correction demonstrated. | Follow up actual level or continuity problems. Keep overload telemetry and fault containment. |
| R05–R07 · hosting and racks | LADSPA and LV2, generic controls, reusable nested racks and live edits within supported plugin capabilities. Mixed editing has private evidence. | Record gaps with actual presets, state and nested editing. Floating native editors precede any embedding work. No blanket format compatibility claim. |
| R08, R12 · service and recovery | GUI-independent operation, scanning, validation, isolation, selective holds and transparent restart. Normal restart confirmed by owner. Interruption recovery demonstrated privately. | Fix [recovery after a PipeWire restart](#recovery-after-a-pipewire-restart). Observe hardware changes as they occur. Shared scheduling under a stalled worker remains unresolved. |
| R09 · workspace | View-mode layouts, named views, canvas and inspector refinements, file selection, Settings and footer correction installed. | Check desktop clipboard, dialogs, focus, scaling and redraw during use. Keep [UI cases](UI-backlog.md) for regressions. |
| R10 · monitoring | Meters, rate, quantum, worker health and logs. Some continuity and latency evidence remains external. | Verify accelerated meter responsiveness and review Clarett ERR deltas against comparable Carla use. Separate end-to-end latency from plugin reports. Revisit the Discord settings glitch or shimmer if observed. |
| R13 · documents | Native JSON transfer, independent copies, configuration and migration delivered. | Keep session data backed up separately from binaries. Carla import remains optional. |
| R11, R14 · later scope | VST3, CLAP and external automation are outside this delivery. | Revisit with concrete plugin or control needs and separate approval. VST2 remains conditional. |

**Future functional backlog** · Dynamic virtual device creation and the plugin test laboratory remain planned for separate work.

**Alongside daily use**, check actual transcription of both speakers and exclusion of unrelated playback. Two-way Discord, both virtual microphones and mixed recording already have desktop evidence. A connected Transcribe Source alone cannot demonstrate transcript quality. Keep the [setup-cycle anomaly](reports/installed-headroom.md) and public acceptance limits on record. No extra pressure runs, upstream polling, plugin expansion or release decision follows from this review.

**Packaging** is standardised. Build with `scripts/package-studio`. The only current upgrade entry point is `target/studio-kit/install`. The [handover](productionizing/owner.md) describes intentional upgrades. Historical kit names identify old evidence only.

## Recovery after a PipeWire restart

**Open defect · R08, R12 · 22 December 2026.** With Shoal running, the owner restarted PipeWire, pipewire-pulse and WirePlumber to reload `99-custom-sinks.conf` after removing three unused Master nodes. Shoal did not recover. **Retry (R)** reattaches the GUI to the service and did not restore audio. The logs do not establish which service or worker operation failed.

**Verified workaround.** Once PipeWire was back, the owner ran `shoal stop` then `shoal start`. All five racks resumed rendering. The live graph had 35 active links and four saved routes waiting for absent Chromium and Omaview streams. Revision 564 was unchanged. For planned configuration reloads, stop Shoal before restarting the audio services and start it again afterwards.

**Acceptance criteria**

- Detect loss of the PipeWire server with or without the GUI attached. Show the disconnected state, discard stale object identities and reconnect when the configured server returns.
- Rebind devices by stable identity, recreate healthy workers and restore saved routes once. Preserve deliberate stops, pauses, fault holds, external ownership and layout. Leave absent endpoints waiting. Avoid duplicate workers, duplicate links and session revision changes.
- Verify recovery without restarting Shoal or pressing **R**. If recovery cannot complete, identify the affected path and provide an actionable recovery step. Confirm that normal shutdown still works.
- Retain this incident as a regression case. Record the trigger, observed failure and verified recovery for future interruption reports. Update the owner guide with the supported behaviour and any remaining limits once verified.
