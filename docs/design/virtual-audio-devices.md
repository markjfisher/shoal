# Shoal-managed virtual audio devices

**Proposal for review** · [Roadmap](../roadmap.md) · R01–03, R08–10, R12–13

Create application buses directly in Shoal without requiring a PipeWire drop-in. Preserve stable application destinations across login, upgrades, server loss and optional migration.

**Owner workflow.** In **Devices → New virtual device**, choose **Playback output** (e.g. Chrome Audio) or **Microphone** (e.g. Discord Microphone), enter a display name and create a stereo pair. Preview the stable PipeWire name and allow editing it before creation. Show the card once its real ports appear. Support renaming the display label without changing routing identity. Show affected clients, saved references and default status before removal. Keep external devices clearly labelled and outside these management actions.

**Proposed design**

- Store reusable definitions once in the user's XDG Shoal configuration, independently of sessions. Give each definition a UUID, stable node name, label, class and channel map. Sessions retain their existing virtual selectors and layout. A session switch or import must never silently create or remove desktop devices.
- Have the headless service request native PipeWire adapters using `support.null-audio-sink`. Playback exposes playback inputs and monitor outputs. Microphones expose input and capture ports. Check that the server permits creation and that WirePlumber exposes the expected ports and desktop choices. Avoid generating a replacement PipeWire drop-in.
- Prefer server-lifetime nodes so closing the GUI or upgrading Shoal leaves application targets present. Prototype ownership verification and cleanup first. Reuse only verified managed objects on reattach. A matching name alone never authorises adoption or deletion. Report collisions and missing capabilities without disturbing other devices. Provide explicit removal of managed objects, including before uninstall.
- Restore missing definitions once per server generation before resolving dependent routes. Preserve deliberate deletions. Check the login race with applications that start before Shoal. Keep Null Audio as this desktop's default for unassigned playback and preserve the existing capture default. Never silently choose a different physical output or change a user's later default choice.
- Set volume behaviour explicitly for new devices. Verify gain and mute on the actual outgoing samples for both classes, including independent microphones. Preserve imported monitor behaviour. Keep the [known driver and monitor timing findings](../reports/D5-sinks.md) separate from functional acceptance.

**Migration and acceptance**

1. Preview a read-only inventory against the [external ownership requirement](../../PROJECT.md#22-existing-audio-graph). The current drop-in has eight stereo sinks (`null_sink`, `games_sink`, `music_sink`, `desktop_sink`, `chrome_sink`, `discord_sink`, `slack_sink`, `recorder_sink`) and three stereo sources (`mic_sink`, `discord_mic_sink`, `transcribe_sink`). The historical Master nodes are gone. Preserve exact names, classes, labels, channel order and monitor options. Flag unsupported entries and conflicts before any handover.
2. Stage definitions as inactive while the external devices exist. Only after separate owner approval, back up the original file and arrange a controlled handover with the drop-in disabled. Verify external instances have gone before activating replacements. Never edit or destroy an external node. For rollback, deactivate managed definitions, remove only verified managed instances and restore the original drop-in and defaults.
3. Demonstrate creation and removal of a new bus without restarting PipeWire. With the old file absent and GUI closed, verify all eleven appear exactly once after login and server restart. Confirm Chrome playback, WoW and Omaview destination rules, Discord input/output, recording and transcription sources, saved positions and stereo links without repatching or rewriting sessions. Check that ordinary Shoal upgrades retain targets and that Carla can still use them. Leave migration optional for desktops that retain external definitions.
