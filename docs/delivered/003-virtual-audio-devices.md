# 003 · Shoal-managed virtual audio devices

23 December 2026 · R01–03, R08–10, R12–13 · Candidate ready for owner review

[Operating guide and optional migration](../virtual-audio.md) · [Original design](../design/virtual-audio-devices.md) · [Delivery index](README.md)

The Devices panel now separates virtual audio from hardware. The service creates stereo playback buses and microphones independently of the GUI and session. A new bus has low desktop priority. Reattachment checks the server cookie, object serial, adapter, name, class and Shoal marker against a runtime ownership record. Removal also checks the current graph and reports affected peers and session routes before confirmation.

An optional import preserves existing node identities and monitor settings. The owner can change whether playback volume affects a staged output's monitor before activating it. Activation and deactivation operate on the imported group. Ordinary installation leaves the external graph in place.

## Private evidence

- Production binary tests passed with 82 successes and three opt-in tests skipped. Clippy passed for production binaries and the GUI QA build checked successfully.
- `tests/production/devices` ran the opt-in native lifecycle test with isolated PipeWire and WirePlumber. Playback monitors and microphone capture returned stereo samples of 0.25 and −0.125 at unity, 0.125 and −0.0625 at half gain and zero when muted. The existing playback default remained selected. Reattachment reused the same instances. Foreign names and stale serials prevented takeover or deletion.
- `tests/production/virtual_service.py` exercised the release service without a GUI. It created, renamed and removed a bus, rejected a stale preview, changed and restored a staged monitor option, restored eleven test devices across server restart and deactivated them. Session bytes stayed unchanged. A separate read-only copy of the desktop drop-in staged eight outputs and three microphones. External name collisions prevented activation.

## Owner evaluation pending

The running desktop has not been migrated. Try creating a spare bus alongside the external definitions first. After an optional handover, check desktop defaults, login order, GUI-independent restoration, application choices, stereo routes, positions and ordinary upgrades. Include Chrome, WoW, Omaview, Discord, recording, transcription and Carla fallback as used. Apps starting before Shoal may need to reopen a stream. This delivery leaves [public qualification and historical timing findings](../qualification.md) unchanged.
