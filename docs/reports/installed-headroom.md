# Installed studio · overload and session corrections

22 December 2026. Follow-up to [the first installed kit](installed.md). All new processing tests ran on private PipeWire servers. The desktop installation, studio, holds, Carla and qpwgraph were left alone during the correction.

## Desktop incident and rollback

The first kit found the correct user session from outside the checkout. Its launcher crashed printing a null native report after activation. The service continued. The owner confirmed layout restoration, immediate Chromium playback on both Null and Chrome, and Omaview restoring both Desktop channels alongside Null after seeks without disturbing YouTube. The explicit target upgrade produced schema 6.

When the owner raised Omaview to 150%, both audible streams stopped. Both stereo pairs for each application remained present. Master had no plugin stages, exited with code 27 and was quarantined. The other four workers kept their PIDs. Clarett capture ERR went from 62 to 64 between observations. Playback stayed at zero. These snapshots cannot date the errors precisely or attribute them to the fault.

After shutdown there were no Shoal objects and all 16 external pairs remained. Restoring Carla and qpwgraph produced 45 distinct links, both processed microphone paths and working YouTube. Capture ERR held at 64 and playback at zero during 59 running observations at 48 kHz / 1,024. Null Audio remained default, changing from muted 100% to unmuted 95% after restoration, with no monitor outputs connected. This is a short reference. Live speech, real Discord communication, mixed recording, transcription and matched continuity assessment remain open. The local snapshots are in `~/shoal-handover-DMhPfIyW`.

## What changed

- **Float processing.** The production C adapter still had a preview guard on every output sample. Its ±1 test shared exit 27 with general render failures. The archived kit reproduced that exit on a valid ±1.25 signal. This establishes a sufficient cause consistent with the incident. No desktop sample recording identifies the offending sample.
- **Boundary contract.** Shoal publishes F32 DSP planes. Finite audio may cross 0 dBFS through processing and across those ports. Peak, RMS, held peak and over-range remain observable. The CLI also identifies overloaded output channels by held peak. A high hold may describe an earlier window. There is no implicit limiter, gain adjustment or clipping. Owners should trim if needed before a bounded destination. The actual device-format converter owns conversion to integer range. Downstream clipping is possible even when Shoal remains healthy.
- **Containment.** The adapter rejects the complete block before publication on renderer failure, preserving silence and explicit quarantine. Existing plugin checks for unwritten or non-finite outputs, invalid controls, graph arithmetic, buffer, cycle and worker supervision remain. Final F32 validation distinguishes non-finite output (29) and catastrophic magnitude (30). The latter uses |x| ≥ 2^64, where instantaneous power could no longer fit in binary32. The comparison avoids actually overflowing a multiply. This is a numerical backstop, neither a listening-level guarantee nor a detector of every possible unstable plugin. Invalid plugin output can still be caught earlier as renderer fault 27. No DSP buffers or extra cycles were added.
- **Startup.** Missing native, progress and last-clock reports now display “no clock observation” while other fields remain available. The old launcher reproduced the null-report exception offline.
- **Layout.** View remains the default. It allows arranging nodes, editing bookmarks, Ctrl+S and Save / Discard / Cancel on close. The service still checks the expected revision, session identity, routes, selectors, chains and rack content on layout writes. Audio editing remains opt-in.
- **Persistence.** The 348 → 394 jump was two document writes for each of 23 automatic creations. Pending creation and policy withdrawal now use runtime job state and the durable UUID-bound running marker. Stale storage still prevents dispatch. Clean stop cannot clear the marker during a pending request. Crash recovery requires review. Unknown outcomes, disconnects with outstanding jobs and deliberate divergence remain guarded. Real user edits still save. No revision rollback is attempted.

## Private checks

The headroom probe drives a real LADSPA instance at ±2.5 through a 0.5 mixer send. The downstream native receiver must see all 16,384 alternating samples at exactly ±1.25, then ordinary samples on the same worker. The held overload must survive return to normal. The extreme finite injection instead requires quarantine before publication and an unchanged healthy peer. Separate tests cover invalid plugin output, death and stall.

The view-mode GUI test moves Master, creates bookmarks, saves through the native close request, reopens and recalls views repeatedly, moves again and saves with Ctrl+S. It compares processing and route documents and checks link identities. Two legacy race tests previously waited for the transient JSON pause. A QA-only signal now marks the same pre-dispatch interval. The storage failure test now requires that activation created no backup before obstructing its destination. These harness changes preserve the external-link, stale-dispatch and failed-write assertions.

The early test runs exposed the old synchronization assumptions, missing QA environment selection and test probe cleanup. An initial extreme test wrote only one sample, correctly tripping the plugin's unwritten-output check. The corrected probe fills the entire block. Logs are retained under `target/repair/`.

### Candidate verdict

**Corrections demonstrated privately. Full automatic-start qualification failed.** The review archive is `target/shoal-08d46591be2288d5.tar.gz`, SHA-256 `2216db4b94a8414b5c4deb8e06ea0565bc721dae5080629a814c325078b41f48`. It has not been installed on the desktop.

- Production unit and signal suites passed 68 tests. Four were ignored in that invocation. The three ignored release helper tests passed separately, including native PCM, handover and allocation checks. Clippy and formatting passed.
- The installed private runner passed nullable telemetry, migration, multiple clients, mixed chain edits, 100 applied changes, port replacement, emergency recovery, plugin failures, missing endpoints and ten player recreations. The session and previous revision file were unchanged across automatic restoration, including mtimes. The reviewed archive passed both the exact ±1.25 test and the extreme output test.
- At 48 kHz / 1,024 the matched control and supervised runs each scored 1,835,008 samples with zero wrong. The supervised maximum absolute error was 2.385e-7 or less. No reported xruns, late worker callbacks or worker discontinuities. **One incomplete driver cycle** on driver 17 at 787991365917080 ns preceded the first source callback by 853.365 ms and the first stimulus by 960.013 ms. No samples from that setup interval were available to the independent receiver. The unchanged whole-run assertion failed. The earlier build passed this assertion. Timing alone establishes neither cause nor harmlessness. The historical fully inhibited setup exception does not transfer to automatic startup.
- Preserved the failed capture and checksums outside the checkout under `~/shoal-handover-DMhPfIyW/qualification-08d46591be2288d5/`. Local originals are in `target/qualification-sJRbcPnI/supervised` and `target/repair/review.log`. No compensating delays, device changes or exploratory reruns. Public D5 remains open.
- Headless GUI and dispatch-barrier tests used the QA build. The GUI case passed in view mode. Both stream arrival orders, explicit target exclusion, stale dispatch, confirmed retirement and link-only divergence passed. M2 printed all passing cases through WirePlumber divergence. The combined shell ended with signal 15 after those results, so its exit status is not a clean pass. C4 passed all 14 checks in its separate run.

The unchanged signal gate stopped the integrated script. Running its independent fault cases separately on the same private installation gave the following results. Healthy samples and all eligible target samples matched. Replacement followed explicit recovery. Synchronous scheduling isolation still failed under intentional stall.

| Injection | Quarantine upper bound | First replacement output | Healthy blocks correct | Incomplete driver cycles |
| --- | ---: | ---: | ---: | ---: |
| Worker death | 20.84 ms | 318.75 ms | 58/58 | 0 |
| Callback stall | 763.35 ms | 1,064.49 ms | 93/93 | 35 attributed |
| Invalid output | 32.17 ms | 337.52 ms | 60/60 | 0 |

### Next desktop handover, only after review

Keep the existing installation stopped. The working XDG studio is now **schema 6, revision 426, 43 routes**, with the Omaview additions and Master held. Preserve the current config, data and state together before updating. Do **not** repeat the initial revision 348 migration or delete the hold. After separate approval, install the reviewed kit into the existing prefix with Shoal stopped. Use the [one-manager handover](../productionizing/owner.md#one-manager-at-a-time) with monitoring down. Expect Master to require explicit **Restart…** after reviewing its connections, trim and cause. Check quiet output before ordinary playback. Do not reproduce boosted levels on headphones. Keep Carla and qpwgraph available for immediate rollback.
