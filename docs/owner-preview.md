# Archy owner candidate · private handover sheet

**Historical handover only.** The [latest trial and rollback](reports/owner-transition-baseline.md) are complete. The [proposed installed workflow](productionizing/README.md) supersedes this procedure for the next candidate.

**[Controlled desktop trial](reports/owner-desktop.md) complete. Rollback verified. Two-day evaluation on hold for review.** The [readiness correction](reports/owner-daily.md) is staged for review. The [previous candidate](reports/owner-streams.md) is archived. The [Voice build](reports/owner-voice.md) initially failed socket verification. After the [socket correction](reports/owner-socket.md), an independent topology change interrupted the desktop trial. The owner restored Carla and qpwgraph. See the [routing decision](milestones/routing-scope.md) and [private qualification](reports/owner-routing.md). No desktop activation or daily cutover is authorised by this document. Obtain separate owner confirmation for handover, staging and arming. Public D5 remains failed.

## Next desktop check

**Awaiting owner authorisation.** Keep the existing [preflight](#before-a-separately-authorised-trial), [separate stage and arm decisions](#trial-commands--only-after-authorisation) and [mandatory rollback](#mandatory-rollback-even-on-success). No automatic shutdown. Stop on an unexpected route, duplicate, dropout, unexplained ERR increment, feedback, clipping, changed profile or worker fault. Silence hardware first and retain evidence.

1. **Carla reference.** Confirm Null Audio is default. Null Audio and Microphone Input should both be 100% after the owner's corrections. Leave all other levels as agreed. At 48 kHz / 1,024, observe ten minutes of normal playback, browser restart and call activity. Save driver samples privately with `umask 077` then `pw-top -b -n 601 > target/owner/daily/carla-before.txt`. After handover repeat with `shoal-active.txt` during comparable work. Note times and compare start/end ERR deltas on the same Clarett capture and playback identities. Record inhibited setup separately. A node replacement or counter reset breaks the comparison. Mark unmatched workloads inconclusive.
2. **Ordinary apps.** After approved bring-up, verify the [browser check](#browser-check-during-authorised-playback) including overlapping windows, Null plus stereo Chrome Audio, and pavucontrol opening and closing. Try the local player and seek. If a target is declared or identity is weak, turn **Remember** off before dragging to Desktop Audio. A recreated temporary stream may need repatching.
3. **Real private Discord call.** Select Discord Microphone and Discord Audio in Discord. Verify both wet feeds locally, then have a consenting peer confirm clear voice and speak back. Check their audio reaches Discord Audio exactly once per channel and has no extra Chrome feed. Check browser playback again after the call. A default test sound or mic loopback cannot establish a working call.
4. **Mixed recording and transcription during the call.** With permission to record and transcribe, run `~/.local/bin/pipewire-recorder.sh start`. Verify both Recorder Sink monitor channels feed the recorder. Select Transcribe Source in the transcription client and verify its actual inputs. Speak distinct short phrases locally and remotely, then briefly overlap. Run `~/.local/bin/pipewire-recorder.sh stop`. Check both voices on both recorded channels, headroom, no duplicate or dry feed, and recognisable phrases from both speakers in the transcript. Missing peer, client or consent leaves those checks open.
5. **Layout and exit.** In managed edit move Master, add a named view, Save and close, then reattach with `scripts/owner-preview --voice gui`. Verify layout, sound and links. Inspect any **Routes** exceptions before Resume. Finish with verified rollback even on success. Review the result before deciding on the two-day evaluation.

## Local kit and checks that need no audio server

From the checkout root, keep `target/owner` private and backed up before cleaning Cargo outputs. The profile, hardware selectors, snapshots, session and binary containing that profile must stay off Git. No system install or autostart.

```sh
(cd target/owner/voice/release && sha256sum -c SHA256SUMS)
(cd target/owner/baseline-20261221T141000Z && sha256sum -c SHA256SUMS)
target/owner/voice/release/shoal --validate target/owner/voice/release/studio.json
```

The corrected supervisor SHA-256 is `a071526af1c2c8fc34dbb2710905cbc52d4be5fd9e33687fbc8e3a2b7745e4bd`. Compare with the [review manifest](reports/owner-daily/release.txt). Use `--voice` throughout. Omitting it selects the earlier unity profile. Never run both. The first command checks both executables, the approved template and the four installed plugin libraries. Any change requires review. Local working data live in `target/owner/voice/local`. First start copies the approved document once, preserving UUIDs. Never overwrite this working copy to clear a pause or bypass crash review. Review all persisted output changes on subsequent starts. Processing edits remain limited to output attenuation up to unity and mute. The 39 studio routes remain pinned. Additional saved application routes, pauses and the working revision can change. Check the actual session as well as the release hashes. Keep the physical safety controls accessible throughout.

## Local handover preferences

Edit `target/owner/voice/local/config/shoal/handover.json` while the preview is stopped. The file is already provisioned for this trial. The [example](../tests/owner/handover.json) records the original exclusions. Keep these for the first handover. For another setup, `block_processes` lists exact current-user Linux process names (comm) and `block_nodes` lists exact PipeWire node.name values. Both lists are required. Use an empty list to disable that name check. Missing or invalid policy prevents startup. The supervisor snapshots it at startup and shows it in `owner_preview.handover`. Imported documents cannot change it. Staging and arming check the lists. They do not replace the routing, identity or ownership safeguards.

## Disarmed check only · after confirmation

Leave the current studio running. In terminal one run `scripts/owner-preview --voice start`. In another terminal run `scripts/owner-preview --voice inspect` once scanning finishes. Look for live observation, inactive service, unarmed owner preview, the expected server and socket peer, no worker PIDs and no owned links. Pending or unavailable rack endpoints are expected here. Do not stage or arm. Run `scripts/owner-preview --voice stop`, check supervisor exit and compare the graph to the precheck. Stop and inspect any mismatch. This check is separate from the trial below.

## Before a separately authorised trial

1. The owner determines the trial duration. Reserve time for rollback. There is no timed shutdown. Recheck the Stage 2 baseline immediately before handover. Preserve it and capture a fresh dated snapshot including xrun counters. Resolve any drift before continuing. Compare current `pw-dump`, `wpctl status -n`, Carla project including unsaved controls, qpwgraph profile/activation, app device choices, autorun and volume settings against the captured originals. Check external master filter is unity and no other policy will reconnect replaced edges.
2. **Fill this sheet before starting Shoal.** Use the same quiet speech, playback and call workload for Carla and Shoal. Record Clarett Pro Audio AUX map, actual 48 kHz / 1,024 clock, levels at input and each destination including both virtual mic volumes, makeup, peak headroom, total delay to local recording, call delay, CPU, RSS and incremental xruns. Record the accepted ranges with the owner. No agreement or missing baseline means no handover.

| Measurement | Carla baseline | Agreed limits | Shoal trial | Carla restored |
| --- | --- | --- | --- | --- |
| Speech peak/RMS and delay at both wet feeds | −3.56 / −21.89 dBFS, 62.67 ms correlation | speech within 3 dB, comparable suppression, no objectionable delay | — | — |
| Call quality and delay | verify before handover | no objectionable delay or dry feed | — | — |
| Playback, Line, recording peak/RMS and clipping margin | repeat passage, verify Line and recorder | playback within 1 dB, no clipping | — | — |
| CPU/RSS, deadline headroom, new xruns | refresh counters | no new unexplained xruns or dropouts | — | — |

3. Close all call, streaming, capture and playback clients. Independently mute capture, turn physical monitoring down, check direct monitoring and disable competing auto-restore for this window. When confirmed, the owner stops qpwgraph and Carla using their usual scripts. Verify both have gone, including ports. Check `pw-link -l` and `wpctl status -n`. Retain existing external links, including Discord AUX2/3. If a required path has a conflict, an unintended duplicate, an unresolved binding or a missing feed, abort and roll back. Closing a patchbay can leave links behind. Never use bulk disconnect.
4. The Clarett was the default capture device. Apps must explicitly select the intended virtual source. Verify per app and check actual connections before opening capture. Never assume a default is wet. Review the historical USB raw-mic rule before restoring the patchbay.

## Trial commands · only after authorisation

Run in the checkout. Keep terminal one open and record its **Supervisor PID** on paper.

```sh
scripts/owner-preview --voice start
```

In terminal two, wait for scanning to finish. Inspect the exact session, server, revision, states, expected routes, endpoint IDs, controls and external owners. Keep capture and monitors physically muted.

```sh
scripts/owner-preview --voice inspect
```

**For staging, close all audio consumers and independently mute the hardware.** The approved setup exception applies only during fully inhibited routing with zero render authority. Shared scheduling may still be disrupted. A private start recorded an incomplete driver cycle while routing was still inhibited. Observe the device clock and xrun counters relative to baseline. Stop on any unexpected event, even if the meters subsequently look normal. A clean counter cannot guarantee continuity.

Only after the inspection is accepted and the owner confirms muted bring-up, run

```sh
scripts/owner-preview --voice stage
scripts/owner-preview --voice status
```

Type `stage` only to authorise the reviewed muted bring-up. Verify five bound workers with safety mute, all 39 required routes satisfied by single active links, no required pauses, no unintended dry substitution, no feedback and correct signal sums. External buses and the direct Discord monitor remain outside Shoal's mute. If policy suspends a required path, abort rather than forcing a driver or changing the graph to pass. Recheck stable bindings, zero render authority, Voice plugin order and settings, and obtain separate owner confirmation before typing `arm`.

```sh
scripts/owner-preview --voice arm
scripts/owner-preview --voice status
scripts/owner-preview --voice gui
```

Require the same peer, all five permitted with applied controls and advancing meters. In `status`, verify each entry of `muted_workers` has a current binding, `render_permitted=true`, `safety_mute=false`, equal requested and applied sequences, no fault and advancing native sample counts. The global `owner_preview.armed` flag alone is insufficient. Healthy workers can retain their authority when another is quarantined. A replacement has no render authority until its own links are confirmed and explicitly reviewed. End this trial on any such fault. Do not test crash recovery on the desktop. A stale decision needs fresh inspection. Closing the GUI leaves workers running. Reattach with the same GUI command. Check quiet playback at low level first, then Line, wet local Voice on both mics, chat/recording, the full mix, deliberate mute, a private call and GUI reconnect. Calibrate speech only with the owner present. Never substitute raw capture. Stop immediately on a changed profile, unexpected audio, missing control, dropout, clipping, feedback, wrong route, unexplained xrun, fault or exceeded budget. Do not re-arm through a fault during the trial.

## Browser check during authorised playback

The retained revision 176 already includes both Chromium rules. For this retrial skip manual creation if the rules are present. With the browser closed, two waiting application rules can produce partial status. Require all 39 pinned routes to pass their usual checks. Inspect the saved rules before arming. A pause or an unexpected match requires review.

1. Leave Null Audio as the default. Start Chromium with a low-level passage. Leave its existing Null Audio links alone. In Shoal click **Managed · view** once to enter **Managed · edit** for this window. Enable **Stereo** and keep **Remember** checked.
2. Only for a new rule, drag Chromium’s left output to Chrome Audio’s left playback input. Check both proposed channels before releasing. If channel metadata only supports a single wire, patch the right channel separately. Verify solid wires, the original Null Audio connection, a single Chrome feed per channel and normal playback. No pavucontrol move is necessary.
3. Close the browser fully. The saved rules should wait when the streams disappear. Reopen and play the same passage. Each matching default playback stream must have both channels to Chrome Audio while retaining its original Null connections. Check both ears from the start. When streams overlap, verify both have stereo links before either retires. One remaining stream should keep its original links. Check **Routes** and the actual port pairs. Stop on missing audio, a missing channel, a pause or a duplicate. A stream with different identity, class, media name or port metadata requires separate review.
4. For an unsaved connection turn **Remember** off before dragging. It ends on disconnect, endpoint removal or service exit. Closing the GUI leaves the service running. For a single match, removing a Shoal-managed wire also forgets its rule. When a rule has several matches, use Routes → Forget and review all owned matches for that channel. External matches stay connected. An independent disconnection while endpoints remain pauses its rule. Use **Routes → Resume** only after checking the reason.
5. External removal is optional. Do **not** use it to add an audible feed. Select a single expendable external wire in edit mode, choose **Disconnect external…** in the inspector and review the endpoints, link and serial. Cancel unless removal is intentional. Forget a saved external match first. Pinned studio connections stay protected. Another manager can recreate its connection, and stopping Shoal cannot reconstruct an external link you deliberately removed.

Leave the system default and application choices untouched. Check the real routes in the graph. A separate external consumer can read any input available to it. Shoal only guarantees its own wet path. Do not continue the trial on a fault, including a **partial** rack status. Keep the GUI available for diagnosis, mute the hardware and roll back.

## Mandatory rollback even on success

1. Independently silence hardware and close consumers. Stop from another terminal. Check that the supervisor exits.
   ```sh
   scripts/owner-preview --voice stop
   ```
   A stale review does not confirm shutdown. Keep hardware muted, inspect status and obtain a fresh stop review once retirement is visible. For an unresponsive service or unavailable review use the recorded numeric **supervisor** PID, never the server PID. The helper checks UID, executable, command and socket, then signals only the pinned process via pidfd. Worker parent-death handling is a backstop. Check for survivors.
   ```sh
   scripts/owner-preview --voice emergency SUPERVISOR_PID
   ```
2. Keep muted until `ps -C shoal -C shoal-ladspa -o pid,ppid,args`, `pw-link -l` and `pw-dump` confirm no preview workers, ports or owned links. Close the GUI separately. If uncertain, stay muted and investigate ownership. Never restart PipeWire or WirePlumber for cleanup.
3. Check the saved hashes and original paths. The owner restores Carla and qpwgraph with the existing scripts. Only if those launchers are unavailable and neither application has restarted, the equivalent manual order in separate terminals is
   ```sh
   carla "$HOME/.config/audio/main-archy.carxp"
   qpwgraph -a -m "$HOME/.config/audio/pb-archy.qpwgraph"
   ```
   Restore original launch policy and app assignments once. Confirm exactly one intended feed per path, original external owners, defaults, volumes and plugin settings. Check intended application assignments and wet paths, then a low-level local recording and playback against baseline before reopening clients. Preserve session and evidence. To uninstall after verified rollback, archive the kit and move the local preview directory out of the checkout. No global configuration to remove.
4. Daily use requires another decision after a successful trial and rollback, then the two-day check in the [approved plan](milestones/owner-preview.md).
