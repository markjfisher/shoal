# 003 · Shoal-managed virtual audio devices

23 December 2026 · R01–03, R08–10, R12–13 · Functionally accepted on the owner desktop

[Operating guide and optional migration](../virtual-audio.md) · [Original design](../design/virtual-audio-devices.md) · [Delivery index](README.md)

The Devices panel now separates virtual audio from hardware. The service creates stereo playback buses and microphones independently of the GUI and session. A new bus has low desktop priority. Reattachment checks the server cookie, object serial, adapter, name, class and Shoal marker against a runtime ownership record. Removal also checks the current graph and reports affected peers and session routes before confirmation.

An optional import preserves existing node identities and monitor settings. The owner can change whether playback volume affects a staged output's monitor before activating it. Activation and deactivation operate on one source file at a time. Ordinary installation leaves the external graph in place.

## Private evidence

- Production binary tests passed with 82 successes and three opt-in tests skipped. Clippy passed for production binaries and the GUI QA build checked successfully.
- `tests/production/devices` ran the opt-in native lifecycle test with isolated PipeWire and WirePlumber. Playback monitors and microphone capture returned stereo samples of 0.25 and −0.125 at unity, 0.125 and −0.0625 at half gain and zero when muted. The existing playback default remained selected. Reattachment reused the same instances. Foreign names and stale serials prevented takeover or deletion.
- `tests/production/virtual_service.py` exercised the release service without a GUI. It created, renamed and removed a bus, rejected a stale preview, changed and restored a staged monitor option, restored eleven test devices across server restart and deactivated them. Session bytes stayed unchanged. A separate read-only copy of the desktop drop-in staged eight outputs and three microphones. External name collisions prevented activation.

## Desktop trial and removal correction

The owner created Test Audio alongside the external definitions, added and recreated temporary stereo sends from Chromium and verified meter response, gain and mute independently of Chrome Audio. Revision 575 stayed unchanged. Rename preserved the PipeWire name. The removal review showed Chromium, zero saved routes and the correct default status.

Removing the connected device paused YouTube twice. Manually disconnecting the temporary branch before removal preserved playback. The replacement candidate disconnects the selected devices’ links, waits for PipeWire confirmation and rechecks identity before removing the devices. This also applies to group deactivation. The isolated stereo test verified that the surviving playback and monitor links kept their serials and the captured samples stayed correct during removal. The owner reproduced the pause on the verified installed build `d52cb85224070422` (`d9b05d88`). The sample test alone missed a media control event.

## Chromium pause investigation

A private D-Bus session, PipeWire 1.6.12, pipewire-pulse and WirePlumber 0.5.19 ran the native lifecycle test with a fresh headless Chromium profile playing a local WAV. The player fed both the original stereo sink and a disposable Shoal sink. The following observations came from the private server.

| Removal path | Result |
| --- | --- |
| Disconnect and confirm with PipeWire, then delete | WirePlumber sent MPRIS Pause. Chromium paused while the original stereo links and Pulse stream were still present. |
| Wait for PipeWire idle and another server round trip | Pause still reproduced. |
| Disconnect manually, then delete separately | Playback continued. |
| Delete a never-connected sink | Playback continued. |
| Disable `linking.pause-playback` only on the private server | No Pause, playback continued. |
| Prototype waiting for policy suspension after disconnection | No Pause, playback continued. Suspension took about five seconds. |

In the baseline trace WirePlumber logged its pause decision at 12:41:13.691285, D-Bus recorded the call at 12:41:13.691391 and Chromium logged the pause at 12:41:13.691767. The [WirePlumber policy](https://github.com/PipeWire/wireplumber/blob/0.5.19/src/scripts/linking/mpris-pause.lua) defers updates to its link history across its own core sync. Shoal's sync cannot guarantee that history has caught up. The desktop policy remains enabled.

## Pending removal correction

The replacement service now waits in the background for suspension of playback sinks losing input links. It allows eight seconds for the policy event and checks link absence and device ownership again before destruction. Devices and CLI status report pending removals. Meter subscriptions and automatic restoration skip retiring endpoints. Unrelated routes remain eligible. A reconnect or timeout leaves the node for review and a later retry. See [removal behaviour](../virtual-audio.md#create-a-device).

The opt-in `tests/production/devices chromium` regression uses a temporary profile, local WAV, private Pulse server and D-Bus monitor. Chromium kept the original stereo path and stream, playback time advanced and neither a D-Bus Pause nor a browser pause was observed. The separate native sample check covered playback continuity.

**Desktop pass** · On build `51ff167309e566cc` the owner removed a connected secondary playback device during YouTube playback in Chromium. Audio continued uninterrupted and the owner accepted the delay and messaging. After removal the managed device list was empty, both Chromium channels were active on Chrome Audio and the playback and capture defaults remained Null Audio and Clarett.

## Desktop handover accepted

On build `97124873666b8a1d` the owner selected the existing drop-in, staged eight playback buses and three microphones and enabled linked monitor volume for Null Audio. After backup, only the configuration symlink was removed. The original dotfile remained intact. Shoal stayed running across the PipeWire, Pulse and WirePlumber restart.

Activation produced exactly one instance per staged UUID with all 44 ports. All five racks resumed rendering. Studio revision 580 and the previous route count were preserved, with 35 of 37 satisfied and the Omaview pair waiting. Null Audio and Clarett returned as the playback and capture defaults. Device volumes matched the backup. The owner accepted the result. Login order and individual application behaviour after migration remain observations for daily use. This delivery leaves [public qualification and historical timing findings](../qualification.md) unchanged.
