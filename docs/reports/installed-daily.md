# Installed Shoal · owner desktop review · 22 December 2026

**Continue ordinary owner use with Carla available for rollback.** The owner left build `a00962e1` (installed kit `787f1fb2110fc797`) running. Shoal manages the studio on PipeWire. Login startup remains disabled. This is the start of open-ended use, with no timed cutover or claim of sustained reliability. [Public D5](../milestones/M3-D5.md), historical failures and the [setup-cycle risk](installed-headroom.md) retain their previous verdicts.

## What changed during the trial

The earlier build `cb13689b` restored Chromium and Omaview, including both channels after seeking. The owner reported no quarantine at 150% player volume. During Audacity use, a disappearing PipeWire object coincided with a service disconnect, all five racks quarantining and a failed recording. Normal stop also failed. Emergency stop restored the original 16 external links, and the owner verified Carla playback and microphone activity. The [incident report](installed-retirement.md) covers the private reproduction, GUI revision gap and corrections. The exact retired desktop object remains unknown.

After installing the corrected kit, recovery took revision 427 to 428, paused every route and held every rack. The owner restarted five racks in the GUI. Master returned in place without a reported disconnect or layout reset. At the owner's request the assistant issued **43 individual Resume operations** through the service with fresh expected-state tokens and checked the results. Revision 471 matched 427 apart from the revision number. All 16 external links retained their original serials and ownership. Shoal created 23 studio links. Four application routes waited for matching streams. This demonstrated recoverability and exposed unacceptable routine recovery effort.

## Desktop results on the corrected build

| Exercise | Evidence and verdict |
| --- | --- |
| Audacity | **Passed this retest.** The owner recorded clean speech separately through Microphone Input and Discord Microphone. The former service failure did not recur. Both sources receive the same wet Voice outputs. The GUI shimmer seen during the failure remains unverified. |
| Voice levels | Normal speech measured −15.6 LUFS integrated and −2.3 dBTP. Speech with shouting measured −12.6 LUFS and −2.0 dBTP. Voice peak hold matched LoudMax's −3 dBFS ceiling. Different performances and MP3 encoding limit direct comparison. |
| Real Discord call | **Two-way speech confirmed by the owner** after the remote participant rejoined. During the measured call, Chromium playback #282 explicitly targeted only Discord Audio and capture #358 targeted Discord Microphone. Default streams #277 and #365 each retained stereo Null and Chrome Audio. The owner heard YouTube continue normally. This does not settle the earlier settings-window glitch or soundboard behaviour. |
| Discord level | The virtual source reported 27% and the live capture stream reported 100%, unmuted. Chat mic received strong signal. The remote listener may have found speech slightly loud. No gain or volume changes were made. The source percentage alone cannot establish delivered level. |
| Mixed recording | **Both voices present.** The recorder took both monitor channels from Recorder Sink. The Recording rack received Chat mic and Discord Audio. The owner heard the remote voice twice, consistent with local mic pickup alongside the digital return. No direct YouTube path appeared in the captured routing. The owner did not explicitly confirm complete absence of audible bleed. |
| File check | 8 min 37.85 s, 48 kHz, 16-bit stereo PCM, −19.2 LUFS integrated and −1.1 dBTP. Neither channel reached integer full scale. Channels differed by at most one sample value step. This verifies a mixed conversation, without separate speaker tracks. |
| Transcription | **Open.** Stereo links to Transcribe Source were present. No transcription client output was checked. |

## Continuity and limits

During 155 observations over 35.9 seconds, all five workers advanced without reported faults. Recording peaked at −2.4 dBFS in that window. Clarett capture ERR read 65 at both checks during the call and 66 at the later review. Playback ERR remained zero. Timing and cause of the increment are unknown. The [earlier Carla comparison](owner-transition-baseline.md) recorded 54 → 56 over a different workload. These samples support neither a causal attribution nor a zero-loss verdict.

At 14:37 UTC the service had been up about 29 minutes. All five worker PIDs and all 39 studio link serials matched the post-recovery snapshot. Workers reported zero late callbacks and zero discontinuities at 48 kHz / 1,024 frames. Chromium was connected and only the two Omaview routes were waiting. Revision 472 changed the Chromium capture position and added a recorder position. Routes, processing and both named views were unchanged. The recorder selector includes a file-specific stream name, so position recall on another recording is unproven.

Master held earlier output peaks around +2.2 and +2.0 dBFS. Floating-point processing continued. Downstream clipping remains possible and the cause of those peaks was not isolated. This is separate from the measured recording peaks.

## Proposed next steps for owner review

1. **Continue ordinary use.** Keep the current installation running. Check live transcription with both sides of a call and unrelated playback. Confirm speech attribution by listening and checking text, including whether YouTube enters the transcript. Record audible interruptions, unexpected level changes, worker faults and changes in Clarett counters with timestamps. Review after representative daily use. No artificial stress campaign.
2. **Prioritise transparent recovery in the next correction.** Retain saved intent and deliberate pauses. On restart validate the session, server, identities, graph and live ownership. Restore verified, unaffected paths automatically. Reconcile uncertain operations against fresh evidence before retrying. Preserve fault holds and isolate only paths that require review, such as ambiguous hardware, unresolved divergence, feedback, corrupt state or repeated processor faults. Explain the specific decision needed. Respect explicit stop and disabled autostart.
3. **Private acceptance before replacement.** Require an unchanged healthy studio to recover after interruption with no manual rack or route actions, duplicate links or saved-intent churn. Exercise intentional pauses, external ownership, absent applications returning, interrupted edits, genuine server loss and faulted workers. Verify layout, normal shutdown, emergency fallback and independent signal correctness. Review the replacement separately before installing.

For rollback, follow the [installed handover](../productionizing/owner.md#one-manager-at-a-time). Silence outputs and close audio clients, stop Shoal, verify exit and external links, then restore Carla and qpwgraph. The corrected build remains live by owner choice. Its disconnected stop was tested privately.

Evidence stays local in `~/shoal-handover-426-0rIw06WK/` including `observations.md`, `recovery-428-before.json`, `recovery-after.json`, `call-links`, `call-meters.jsonl` and the second capture-level log. Personal recordings and session files remain outside Git.
