# Controlled desktop trial · 21 December 2026

**Hardware trial complete, rollback verified. Hold the two-day evaluation for owner review.** Candidate `e15b066f` delivered usable live processing on the owner's Hyprland desktop. Browser audio recovered only after manual intervention during ordinary use. Layout saving failed. Strict continuity remains unproven. No further activation, implementation or daily cutover is authorised by this report.

[Handover sheet](../owner-preview.md) · [Previous trial and stream correction](owner-streams.md) · [Operating principles](../milestones/routing-scope.md) · [UI backlog](../history/ui-review.md)

## Scope and evidence

The owner ran the pinned Voice profile on PipeWire 1.6.12 with the Clarett at 48 kHz / 1,024 frames. Carla and qpwgraph were stopped for handover. Staging and arming were separate, with physical precautions during setup. The five synchronous workers were Voice, Line, Master, Chat mic and Recording. The 39 studio routes comprised 23 managed and 16 external links. Two saved Chromium channel rules brought the total to 41 intentions. Null Audio remained the silent default.

This was ordinary use with owner listening, graph events, driver counters and sampled service meters. It was not a sample-identity test, a stress campaign or a two-day soak. The [original D5 failures and scheduling contract](../milestones/D5-synchronous.md), inhibited setup exception and open upstream dependencies remain unchanged. No result here clears an earlier failure.

## Findings

| Area | Verdict | Evidence and limits |
| --- | --- | --- |
| Chromium startup and restart | Demonstrated twice | Immediate audible playback. Four stream instances across two launches, including short-lived overlaps. Each received stereo links to both Null Audio and Chrome Audio. The owner saw one transient stream retire on the repeat. |
| pavucontrol | Demonstrated | Opening and closing it introduced 19 monitor node IDs. All 43 existing link serials and five workers survived, 41/41 intentions satisfied. The playback selector showed Null Audio while the graph also had the audible pair. This candidate did not repeat the earlier disarm on opening the monitor. |
| Remembered routes during Discord use | Failed automatic recovery | Both Chromium rules paused. A later YouTube stream played silently until the owner resumed each channel. See below. |
| Omaview | Partial | Temporary stereo patching to Desktop Audio worked with Remember off. Remember rejected missing `application.id`. Client metadata existed. The owner also saw a pavucontrol move fail to stick across seeking. Stream recreation on seek remains a hypothesis. |
| Voice | Demonstrated with level follow-up | Wet speech reached Microphone Input and Discord Microphone. Both Audacity recordings sounded clean and a little quieter to the owner. No dry feed was needed. |
| Line | Demonstrated | Amiga audio reached Games and Master in stereo after the owner corrected a loose cable. No routing change was required. |
| Discord | Partial | Audible mic loopback with the configured endpoints. The separate speaker test remained silent. No actual call was verified. |
| Recording | Initial failure, corrected externally | Raw capture was selected by the old script. Explicit native monitor capture and the owner's repeat worked in stereo. The silent Discord tone was never verified in the recording. |
| Transcribe | Routing only | Both Recording outputs were linked to Transcribe Source. No independent consumer or transcription result was checked. |
| Live controls | Demonstrated within preview limits | Individual output mutes and a temporary left trim worked. Input gain was refused. No plugin edit was tested. |
| GUI independence | Demonstrated | Repeated GUI exits and reattachments during YouTube playback caused no audible clicks, gaps or volume change. Save and close failed separately. |
| Driver continuity | Outstanding | Clarett ERR rose from 51 to 54. No audible glitch was reported. Cause and sample impact remain unknown. |

### Application routing and the Discord distinction

Before the Discord exercise both Chromium rules were enabled and waiting. Afterwards both recorded **Creation proxy was removed** and **Unconfirmed creation · inspect before resume**. The rules survived in storage. A later snapshot showed two Chromium streams connected only to Null Audio. Explicit Resume restored 2/2 streams on each channel while preserving Null Audio.

This was an uncertain creation outcome. The earlier stale refusal before dispatch has a separate recovery path. A stream retiring during creation is plausible, but the trace does not establish which event removed the proxy. Neither a deliberate user disconnect nor a particular Discord stream has been established as the cause.

During two silent speaker tests, including after reselecting Default and then Discord Audio, the observed Chromium playback nodes advertised no explicit target and linked only to Null Audio. During Mic Test, Chromium captured both Discord Microphone channels. Two playback streams explicitly advertised `target.object=discord_sink` and reached Discord Audio in stereo, alongside other default streams. The owner heard their own voice. These observations explain the different audible results without establishing why the application behaved differently. An earlier audible speaker sound alone cannot establish its path.

The owner wants explicit application choices respected. A browser-wide remembered route is useful for ordinary default playback. Matching a shared Chromium identity alone may also add a second audible path to an explicitly targeted web app. Review that distinction before changing matching semantics. Keep the intentional additive Null Audio workflow.

### Signal and recording checks

- Sampled speech peaks were −25.57 dBFS at Voice input, −6.90 on both wet outputs, −8.76 at Chat mic output and −5.63 at Recording output. Carla and Shoal MP3 integrated levels were −18.3 and −19.6 LUFS for the normal mic, −18.2 and −20.7 for Discord. Different speech, durations, silence and device levels prevent a calibrated gain comparison. Do not derive a gain change from these files.
- After reseating the cable, Line output peaks were −28.38 / −28.43 dBFS and Master output peaks −31.90 / −31.95 in the sampled interval.
- The original script requested `recorder_sink.monitor`. Both observed recorder instances actually received Clarett AUX0/1. The 32.62 s WAV peaked at −25.91 / −84.29 dBFS. The saved qpwgraph profile has explicit Recorder Sink monitor links to pw-record. This establishes intended routing, not what the old script captured on every previous run.
- The working invocation uses `pw-record --target recorder_sink -P '{ stream.capture.sink = true node.dont-fallback = true }'` with stereo 48 kHz signed 16-bit WAV. Both monitor links were observed. The 29.97 s file peaked at −4.2 dBFS on both channels with no full-scale samples. The two channels were nearly identical, so this does not prove independent stereo content. The owner verified clear playback on both channels after the change to the separate dotfiles recorder script. No Shoal rule or qpwgraph profile edit was required. Missing-sink behaviour was not exercised.

### Controls, GUI and driver observations

The owner toggled each Master output mute and restored both. The preview service rejected a proposed −12 dB input gain. Managed edit permits requests within the trial profile, which restricts live processing changes to output trim at or below unity and mute. The Master left trim changed temporarily from −7.58446 to −20 dB and automatically returned after about 30 s. Applied sequence advanced 10 → 11 → 12 on the same worker. The owner heard the attenuation.

Across 180 samples in 190 s, three GUI process IDs appeared and 53 samples had no attached GUI process. All five worker IDs and all 43 link serials stayed unchanged. Callbacks advanced between every sample. No worker fault, lost render permission or late callback was reported in those samples. The service instance and revision 176 survived. ERR remained 54 during this check.

Save and close flashed and returned to the same dialog. The attached GUI sends a layout request which the preview command list excludes. The exact flashed message was not captured. Discard and close allowed exit, giving up unsaved layout edits. Managed audio and routing continued. The inspector opening also shifted the graph under the first click of a rack double-click.

The first ERR increment followed the appearance of PortAudio during Audacity use by one monitoring update. The owner reported no glitch and agreed to continue. Two later increments were observed by the Discord recheck. There is no causal attribution to Shoal, an application or PipeWire. Worker counters and subjective playback cannot rule out lost samples.

## Rollback verified

The owner silenced hardware and stopped the supervisor normally. No Shoal process, node, port or owned link remained. All 16 original external links retained their serials and endpoint pairs. Two additional Chromium links terminated at Null Audio. The original Carla project, qpwgraph patchbay and custom sink configuration matched the saved checksums.

After owner restart of Carla and qpwgraph, all 45 baseline links were present by named endpoint pair. All 49 current links were active with zero duplicate port pairs. The four extra links were a second Chromium stream feeding both Null Audio and Chrome Audio in stereo. YouTube was audible and the owner saw mic activity in Carla. No separate post-rollback wet recording was made.

The owner confirmed two intentional corrections to the starting levels following accidental wheel adjustments in pavucontrol. Retain Null Audio at 100% (previously 75%) and Microphone Input at 100% (previously 88%). Do not normalise unrelated devices. The system default stayed Null Audio. Passive trial monitors were stopped.

## Decisions for review before the two-day evaluation

1. Prioritise the false-pause risk. Reproduce a disappearing stream during dispatched creation privately. Distinguish proven retirement from uncertain outcomes, deliberate link removal and stale pre-dispatch refusal. Verify later streams converge in stereo, unaffected links survive and no duplicate or automatic fight with external edits occurs.
2. Decide how to handle explicit application targets and missing node identity. Test default and explicitly targeted Chromium streams together, ambiguous identities and temporary-only fallback. Preserve ownership, unique device matching and silent defaults.
3. Agree the next preview's editing limits. Allow or clearly disable layout saving, make restrictions visible and make paused routes easy to recover. Keep processing and routing safeguards. See the linked backlog for interaction checks.
4. Before relying on the setup daily, review the ERR evidence and agree on the outstanding risk. Repeat the affected workflows on an authorised candidate, including an actual Discord call or equivalent independent playback, a mixed recording and a Transcribe consumer. Confirm mic levels at the intended device settings. Retain rollback readiness and separate public acceptance.

## Private evidence index

Local captures remain under `target/owner/trial-e15b066f-20261221T180725Z/`. Preserve them before cleaning build outputs. The commit excludes audio, device selectors, session documents, binaries and raw desktop traces.

- Baseline and handover — `SHA256SUMS`, `graph.json`, `handover.json`, `trial.log`, `cycles.log`, `events.log`.
- Browser, application and Discord — `browser.jsonl`, `after-pavu.json`, `omaview-live.json`, `discord-before.json`, `discord-after.json`, `discord-targets.jsonl`, `youtube-check.json`, `youtube-resumed.json`.
- Signal and recording — `speech-meters.jsonl`, `files.txt`, `amiga-recheck.jsonl`, `recording-review.txt`, `monitor-record-links.txt`, `monitor-wav-results.txt`.
- Controls and recovery — `master-trim.jsonl`, `gui-close-before.json`, `gui-close-watch.jsonl`, `gui-close-after.json`, `rollback-cleanup.json`, `restored.json`, `restored-check.txt`, `restored.status`.
