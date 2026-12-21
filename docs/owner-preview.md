# Archy owner candidate · private handover sheet

**First trial rolled back.** The previous [Voice build](reports/owner-voice.md) rejected the systemd socket before staging. See the [socket correction](reports/owner-socket.md). Keep the existing studio running for any separately confirmed disarmed check. Obtain confirmation separately before handover, staging and arming. No daily cutover. Public D5 remains failed.

**Scope update.** The [routing decision](milestones/routing-scope.md) describes the intended replacement for the current guard. This binary can still disarm on independent meter connections. The previous desktop trial ended with verified rollback. No new activation is authorised by this document.

## Local kit and checks that need no audio server

From the checkout root, keep `target/owner` private and backed up before cleaning Cargo outputs. The profile, hardware selectors, snapshots, session and binary containing that profile must stay off Git. No system install or autostart.

```sh
(cd target/owner/voice/release && sha256sum -c SHA256SUMS)
(cd target/owner/baseline-20261221T141000Z && sha256sum -c SHA256SUMS)
target/owner/voice/release/shoal --validate target/owner/voice/release/studio.json
```

The corrected supervisor SHA-256 is `7a42500cbee09fafc1b22e29c5bc3644933e9cced09cb1314df47175992ce1d1`. Compare with the [review manifest](reports/owner-socket/release.txt). Use `--voice` throughout. Omitting it selects the earlier unity profile. Never run both. The first command checks both executables, the approved template and the four installed plugin libraries. Any change requires review. Local working data live in `target/owner/voice/local`. First start copies the approved document once, preserving UUIDs. Never overwrite this working copy to clear a pause or bypass crash review. Review all persisted output changes on subsequent starts. The preview allows output attenuation up to unity and mute only. No live map, plugin, input gain, bypass, connection or session edits. Keep the physical safety controls accessible throughout.

## Local handover preferences

Edit `target/owner/voice/local/config/shoal/handover.json` while the preview is stopped. The file is already provisioned for this trial. The [example](../tests/owner/handover.json) records the original exclusions. Keep these for the first handover. For another setup, `block_processes` lists exact current-user Linux process names (comm) and `block_nodes` lists exact PipeWire node.name values. Both lists are required. Use an empty list to disable that name check. Missing or invalid policy prevents startup. The supervisor snapshots it at startup and shows it in `owner_preview.handover`. Imported documents cannot change it. Staging and arming check the lists. They do not replace the routing, identity or ownership safeguards.

## Disarmed check only · after confirmation

Leave the current studio running. In terminal one run `scripts/owner-preview --voice start`. In another terminal run `scripts/owner-preview --voice inspect` once scanning finishes. Look for live observation, inactive service, unarmed owner preview, the expected server and socket peer, no worker PIDs and no owned links. Pending or unavailable rack endpoints are expected here. Do not stage or arm. Run `scripts/owner-preview --voice stop`, check supervisor exit and compare the graph to the precheck. Stop and inspect any mismatch. This check is separate from the trial below.

## Before a separately authorised trial

1. Reserve at most 30 minutes including checks and rollback. Agree how much time to reserve for restoring Carla. Recheck the Stage 2 baseline immediately before handover. Preserve it and capture a fresh dated snapshot including xrun counters. Resolve any drift before continuing. Compare current `pw-dump`, `wpctl status -n`, Carla project including unsaved controls, qpwgraph profile/activation, app device choices, autorun and volume settings against the captured originals. Check external master filter is unity and no other policy will reconnect replaced edges.
2. **Fill this sheet before starting Shoal.** Use the same quiet speech, playback and call workload for Carla and Shoal. Record Clarett Pro Audio AUX map, actual 48 kHz / 1,024 clock, levels at input and each destination including the two different virtual mic volumes, makeup, peak headroom, total delay to local recording, call delay, CPU, RSS and incremental xruns. Record the accepted ranges with the owner. No agreement or missing baseline means no handover.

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

Type `stage` only to authorise the reviewed muted bring-up. Verify five bound workers with safety mute, 39 satisfied single active routes, no pauses, no unintended dry substitution, no feedback and correct signal sums. External buses and the direct Discord monitor remain outside Shoal's mute. If policy suspends a required path, abort rather than forcing a driver or changing the graph to pass. Recheck stable bindings, zero render authority, Voice plugin order and settings, and obtain separate owner confirmation before typing `arm`.

```sh
scripts/owner-preview --voice arm
scripts/owner-preview --voice status
scripts/owner-preview --voice gui
```

Require the same peer, all five permitted with applied controls and advancing meters. In `status`, verify each entry of `muted_workers` has a current binding, `render_permitted=true`, `safety_mute=false`, equal requested and applied sequences, no fault and advancing native sample counts. The global `owner_preview.armed` flag alone is insufficient. Healthy workers can retain their authority when another is quarantined. A replacement has no render authority until its own links are confirmed and explicitly reviewed. The first hardware trial ends on any such fault. Do not test crash recovery on the desktop. A stale decision needs fresh inspection. Closing the GUI leaves workers running. Reattach with the same GUI command. Check quiet playback at low level first, then Line, wet local Voice on both mics, chat/recording, the full mix, deliberate mute, a private call and GUI reconnect. Calibrate speech only with the owner present. Never substitute raw capture. Stop immediately on a changed profile, unexpected audio, missing control, dropout, clipping, feedback, wrong route, unexplained xrun, fault or exceeded budget. Do not re-arm through a fault during the trial.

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
3. Check the saved hashes and original paths. Restore the single previous owner in order, in separate terminals, only if its normal launcher has not already done so.
   ```sh
   carla "$HOME/.config/audio/main-archy.carxp"
   qpwgraph -a -m "$HOME/.config/audio/pb-archy.qpwgraph"
   ```
   Restore original launch policy and app assignments once. Confirm exactly one intended feed per path, original external owners, defaults, volumes and plugin settings. Check intended application assignments and wet paths, then a low-level local recording and playback against baseline before reopening clients. Preserve session and evidence. To uninstall after verified rollback, archive the kit and move the local preview directory out of the checkout. No global configuration to remove.
4. Daily use requires another decision after a successful trial and rollback, then the two-day check in the [approved plan](milestones/owner-preview.md).
