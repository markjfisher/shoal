# Owner preview · socket activation and local handover policy

The first desktop attempt stopped before staging. The socket advertised the systemd user manager (1763) through SO_PEERCRED. The old supervisor required that PID to run /usr/bin/pipewire. Neither workers nor new links appeared. The owner restarted Carla and qpwgraph. All 41 original edges returned active, including both wet microphones. Four additional Chromium edges accounted for playback. Physical device settings visible in PipeWire matched, ERR stayed at 48 and the owner reported normal playback and mic meters. The trial did not demonstrate Shoal audio. Daily use and D5 remain open.

## Correction

The [new pin](owner-socket/release.txt) changes the supervisor only. The worker, studio and plugin hashes match the [level-corrected kit](owner-voice/release.txt). That kit is preserved locally in `target/owner/voice/release-direct`.

- Keep the launcher, observer and worker on the same expected socket peer PID and UID. A direct PipeWire peer still works. Only the owner desktop path can use socket activation.
- For activation, require the same peer as the user systemd private socket. Query the user pipewire.service MainPID once with systemctl. Verify the same UID and executable, locate a unique listening stream socket for the precise path in /proc/net/unix and require its kernel inode in that service's open descriptors.
- Keep a handle to the process directory and recheck its executable, socket path identity and inherited listener at verified socket opens and before staging and arming. A process replacement or listener change requires fresh startup. No service discovery in audio callbacks. This targets Linux with readable procfs, the conventional Arch socket and executable paths, and standard user service names.
- Application and node exclusions are now [local preferences](../owner-preview.md#local-handover-preferences). The desktop copy retains the previous exclusions. Protected path checks, generation and ownership restrictions remain mandatory.

## Evidence

The explicit identity-only test found peer 1763, server 1782 and socket activation true on the running desktop. It opened no service, audio streams or workers. The isolated listener regression checked a direct process, two same-executable candidates with only one inheriting the listener, wrong executable, process exit, socket replacement and ambiguity. The owner-feature suite passed 66 tests with four ignored by default, including the separately exercised desktop probe. Clippy and the service-only check passed.

[Private handover checks](owner-socket/guards.log) cover local exclusions, invalid configuration, concurrent manager refusal, missing plugins, stale review, protected routing and release. The first test setup used the wrong fixture config directory, then created a directory with insufficient privacy. Both starts failed closed. The corrected fixture uses the existing private root and mode 0700. No production routes were edited. The earlier ten-minute processing results are retained for the unchanged audio path.

Reproduce the synthetic checks with the local kit using `SHOAL_OWNER_VOICE=1 python -B tests/owner/operations.py handover_policy refusals missing`. The desktop identity probe is separate and opt-in via `cargo test --locked --features owner-preview --bin shoal desktop_identity_only -- --ignored --nocapture`.
