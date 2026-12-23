# Archy · private owner candidate · 21 December 2026

See the [subsequent recovery correction and current verdict](owner-recovery.md). Original local release and soak data are preserved in `target/owner/v1`.

**Private qualification failed during explicit worker recovery. Keep Carla active. No hardware trial.**

[Approved scorecard](../milestones/owner-preview.md) · [Kit, trial commands, baseline and rollback](../owner-preview.md). No desktop playback, link edits, hardware tests, cutover, upstream polling or changes to public acceptance. Existing synchronous processing and independent rack workers retained.

## Studio manifest

The owner confirmed the main-archy map, 48 kHz / 1,024 and the simplified Voice settings. Read-only inventory showed Clarett Pro Audio driving at this profile, 45 links at dry preview, the null sink as default playback and physical capture as default source. Pre-existing cumulative ERR 45 is not a trial delta. All 12 external devices and the external master filter stay under their current owners. Actual serial, selectors, port IDs, project and raw settings stay local in `target/owner/{release/studio.json,dry.txt,backup}`. The schema-3 document has five racks, 20 node selectors and 39 mono route intents. Existing matching links satisfy intent without transferring ownership. Preview started zero workers and requested zero releases.

| Source | Path in order | Responsibility |
| --- | --- | --- |
| Clarett capture AUX0 | Voice mono RNNoise → duplicate wet FL/FR to mic_sink and discord_mic_sink | 5 managed legs, no bypass or dry mapping |
| Clarett capture AUX1/2 | Line FL/FR → games_sink | 4 managed legs |
| Games, Music, Desktop, Discord, Slack, Chrome | each monitor FL/FR → master_sink → master_gain_input | 14 observed legs at inventory |
| Existing master_gain_output | Master FL/FR → Clarett playback AUX0/1 | 4 managed legs |
| Discord monitor | Clarett playback AUX2/3 | 2 existing external legs, required before desktop staging |
| discord_mic_sink capture plus Discord monitor | Chat mic attenuation on mic only → sum into Recording → recorder_sink and transcribe_sink | 10 managed legs including both channel pairs |

Individual apps or existing policy choose buses, including any null feed. No historical USB raw-mic rule, sidetone or Carla meter node. Use Shoal metering. Hardware access, policy and external volumes cannot be validated with a unity replica. Snapshot raw channel scalars were 1.59691 on master, 0.686922 and 0.018962 on the respective virtual mics, 0.999954 at external gain input and unity on its output and Clarett. Leave these and the external unity amp untouched. In particular the Discord mic level needs a listening check.

### Gains and plugin choices

Offline DC through the installed Carla gain plugin measured 0.992480, 0.708881 and 0.919999. Multiplying by saved host volumes 0.4827761, 0.5891176 and 0.8776501 gives nominal Line −6.391 dB, Master −7.584 dB and Chat mic −1.858 dB. Each appears once as output trim. This models linear host volume. No physical transfer has been measured.

The two experimental Voice stages measured ×2.95013 and ×2.88894 before their respective ×1.27 host controls, roughly +11.47 and +11.29 dB. They straddled nonlinear suppression. Omit both and the old host scaling. Use unity input/trim and fully wet mono RNNoise with 80% threshold, 302 ms grace, 0 ms retroactive. Calibrate later by agreement.

Both new Arch Zam packages were found at 4.5-1. The saved ZamComp VST3 chunk supplied attack 10 ms, release 202.255 ms, knee 3.4, ratio 2.51421, threshold −24.6 dB, makeup +4.8 dB, slew 1 and external sidechain off. Use LADSPA ZamCompX2 stereo, detector 0, no extra ×1.110534 host boost, then LoudMax Stereo −3.10345 dB threshold, −1.12934 dB ceiling, ISP off. This is a proposed functional substitute. The reference tests Shoal against these actual binaries, not audible parity with VST3. Confirm recording dynamics and levels before relying on this path.

## Authority and limits

Separate owner feature and local compile-time template. No template grants no desktop access. The desktop path requires a private user runtime, exact socket, expected server PID, UID and executable, no QA or private grant, reviewed digest, unchanged template except revision, attenuation and mutes. The rehearsal path retains the disposable M0 configuration and peer checks. The service starts inactive. Stage prepares muted jobs before binding, then explicit arm uses a fresh reviewed expectation, active single links, ownership, live worker generations and validated plugins. The first staging test exposed a readiness deadlock when no job was sent under inhibit. Sending the normal job with all outputs muted resolved it. Cold opens and GUI reconnects cannot grant audio. Output above unity, invalid processing and incompatible rate/quantum inhibit rendering. There is no added latency correction or new driver policy.

Topology observation is asynchronous. A same-user client can patch around Shoal, and connection checks cannot prevent the first sample of an external change. The service checks known competitors before staging/arm, locks its own edits, and monitors approved links and extra contributors. It is not an access-control boundary against arbitrary clients. Keep physical controls and app privacy checks mandatory.

## Private scorecard

**Qualification failed. Keep Carla in service.** No trial request. Nominal signal delivery passed in the replica. Explicit restart of a deliberately faulted worker took down an independent healthy route. The required stop rule ended the campaign there. No production process was stopped or reconfigured. No preview processes remained after teardown.

| Exercise | Evidence and verdict |
| --- | --- |
| Preflight and state | Two full cold starts from one working document bound all five workers and restored 39 active routes under inhibit, with distinct PIDs and fresh manual decisions. Wrong peer, no grant, wrong digest, duplicate manager, stale expectation, missing plugins, ambiguous Games, extra mic contributor and feedback were refused. Removing feedback left a durable pause. No changed-plugin substitution attempted in this campaign. The immutable profile check rejects structural drift. |
| Exact graph | **Passed in replica.** [Native control](owner-preview/control-score.log) and [supervised](owner-preview/supervised-score.log) each checked 1,835,008 outputs. Maximum absolute errors 2.98e−8 and 1.19e−7 respectively. Four wet destinations matched exactly. No unexplained extra delay. |
| Ordinary use | **Passed signal checks.** [Ten minutes](owner-preview/long.log), 28,125 cycles. 432 million generated inputs checked. **0 of 403,200,000 outputs wrong**, no invalid or over-range output, missing driver completion, measured deadline miss or xrun. Wet peak 0.92559. Largest difference 8.1063e−6 on recording/transcription under the 1e−5 plugin tolerance. Direct Discord exact. |
| Operations | [Handover and emergency stop](owner-preview/operations4.log) and [divergence](owner-preview/operations5.log) demonstrated inhibited return, durable pause, owned link retirement, unchanged external links, independent pidfd stop without GUI and inactive cold restart. A simulated former feed was removed first and restored last. M0 has an empty defaults list. Identity loss used invalidation and restoration of the capture device reference. A physical replug and actual policy, defaults, volumes and autostart remain unverified. |
| Faults | **Failed** during invalid-output recovery. Death and stalled callback **blocked** by the stop rule. Previous D5 evidence remains separate. |

### Measurement conditions

Installed PipeWire 1.6.12. Hardware-free M0 with fixture-only 48 kHz / 1,024, synthetic AUX0/1/2, two stereo playback stand-ins, unity external filter bridge, all external volumes unity. No production configuration change. Actual 15 lanes comprise repeatable speech, two distinct Line lanes and six independent stereo sources. Silence before explicit stimulus, then lane isolation and simultaneous input. The source and receiver log each publication, input mask, callback, position and driver. Capture drove as node 17. The predicted one-quantum age applies to its three monitor lanes only, with silence at the origin. Following monitors use the current block. The [direct ABI reference](../../tests/owner/reference.c) advances from observed worker starts including pre-stimulus silence. No PCM search in the oracle. The long replay uses applied sample positions and 240-frame ramps for Master left down to −12 dB, mute, unmute and return. An application joined and left Games. Two early GUI starts were killed at window creation. Two further rendered Wayland attachments under headless Sway were killed with [all worker PIDs and 72 link serials unchanged](owner-preview/reconnect.log). Rendered frames are in the local soak directory.

[Timing and resource summary](owner-preview/measure.log) · [cycle records](owner-preview/soak.gz). The separate speech correlation peak was 0.99538 at 3,008 samples, **62.67 ms** including 1,024 samples of driving monitor age. The remaining 1,984 samples are specific to this wet chain and block size. This does not predict hardware or call delay. Driver start to completion p99/max was 0.301/0.333 ms control, 1.084/1.425 ms short supervised, 0.862/6.999 ms long, leaving at least 14.33 ms of the 21.33 ms budget. Long source and receiver callback p99/max were 46.95/1,078.46 µs and 5.54/80.86 µs. Maximum reported render times in rack order Voice, Line, Master, Chat mic, Recording were 2.936, 2.055, 0.168, 0.225 and 4.479 ms. This build retains worker peaks only. No individual worker p99 distribution was captured.

[360 s process sample](owner-preview/resources.log) averaged 5.00% of one core and 61.02 MiB summed RSS for manager and five workers, excluding server, GUI and probes. [100 status polls](owner-preview/meters.log) gave median/p99/max 40.86/69.67/72.00 ms since the reported driver timestamp. Four consecutive poll pairs repeated at least one counter. This measures telemetry, not display repaint delay. The final receiver snapshot follows the worker status snapshot and includes file-copy time. Do not use their separation as meter latency.

### Blocking incident

[Clean pair](owner-preview/clean.log) · [failed restart](owner-preview/invalid.log) · [offline reconstruction](owner-preview/incident.log) · [original events and PCM](owner-preview/invalid/). Separate two-rack fixture with the existing privately instrumented 1.6.12 server. The disposable plugin inverted AUX1 at half level with NaN injection on ordinal 24. The healthy branch independently carried AUX2 at half level. The matched clean case had zero errors on both branches. Time zero is the start of the obligation consuming the marker, including the driving capture monitor age.

| Synchronous verdict | Observation |
| --- | --- |
| Process isolation | The injected process alone exited at fault. Its links 138/139 disappeared by 28.571 ms, quarantine and reap confirmed by 52.201 ms. Independent PID 2705336 remained bound. **Failed over the full exercise** when supervisor disarm also retired that process. |
| Unrelated signal | 40 correct pre-transition blocks including 15 from injection onwards. Healthy links 140/141 removed by 303.847 ms. Receiver changed from driver 17 to 99 and rejected the next clock position at 325.206 ms. **Failed** regardless of subsequent samples. |
| Shared scheduling | Driver 17 completed all 15 obligations from injection through peer removal on time. Zero incomplete notifications or reported xruns. The bounded internal journal filled at 3.968 s during the failed restart wait. No full-run isolation pass. |
| Controlled recovery | Target blocks 25/26 were all zero at the receiver, then affected links were absent. At 49.951 ms its receiver transitioned to driver 94 and rejected the new position. No inference of continued silence from that gap. Explicit restart requested at 158.684 ms. Link 133 became active at 302.646 ms and disappeared 0.746 ms later. The supervisor reported lost authority, stopped both workers and left leg 0 paused. **Failed** before re-arm. |

This is a Shoal recovery blocker. No evidence implicates upstream scheduling. The owner gate (`e35982a2:src/service/manager/muted/owner.rs`) checks changed generations while the replacement is still inhibited. Its exception admits confirmed owned links but can reject a new registry-visible link before ownership confirmation. The first replacement link and immediate global revocation fit this ordering. The incident did not log the exact rejected predicate, so this remains a leading explanation. The interrupted transaction also reported a storage failure containing the latched disarm reason. The retained intent shows a review pause. No disk failure has been established.

**Next decision requested.** Authorise a focused private recovery correction. Record the failing predicate and test event ordering offline first. Keep replacement output inhibited and distinguish a single in-flight, reviewed, generation-bound creation from an unrelated external edit. Require actual ownership confirmation before granting authority. Never whitelist arbitrary matching endpoints. Preserve global refusal for ambiguous changes. Verify independent links and applied state across restart, and use a downstream witness that records clock changes without terminating capture or rebasing sample identity. Then complete invalid, death and stall checks, close remaining measurement gaps and validate the final binary against the studio. No further live work performed after the stop.

### Build and evidence notes

- [Initial hashes](owner-preview/initial.sha256) cover short comparisons and soak. [Local release hashes](owner-preview/release.txt) cover the pinned candidate used for operations and fault checks. The worker binary is identical. The supervisor changed for template, external-route and capture guards and labels. The ten-minute observation is component evidence, **not qualification of that changed executable**. The real desktop template was validated and dry-previewed only. Private tests used the same gate with fixture identities. No production launch was attempted.
- [Startup](owner-preview/stage.log) and [corrected staging](owner-preview/stage2.log). The [first operations script](owner-preview/operations.log) incorrectly expected arming after a feedback pause. [Separate refusal checks](owner-preview/operations2.log) then exposed the harness waiting only for Live during incomplete identity. [Fault status](owner-preview/operations3.log) required reading code 4 for reviewed shutdown. Another shutdown correctly rejected a stale token during teardown. The harness now observes completed retirement before requesting a new review. The service checks remain intact.
- [65 standard tests](owner-preview/test.log), service-only check, format and owner Clippy passed. Three additional ignored tests [passed serially](owner-preview/isolated.log) with 32 MiB debug thread stacks. Earlier [default stack overflow](owner-preview/ignored.log) and [parallel process-global allocation counter interference](owner-preview/ignored-stack.log) are retained. No changes to the assertions.
- Recheck offline from the checkout with the retained kit. Raw PCM remains local under `target/owner` with [hashes](owner-preview/local.sha256). The fault reconstruction prints a failed verdict. No commands below launch PipeWire.

```sh
python -B tests/owner/score.py control
python -B tests/owner/score.py supervised
python -B tests/owner/long.py
python -B tests/owner/measure.py
python -B tests/owner/incident.py
RUST_MIN_STACK=33554432 cargo test --locked --features owner-preview --bin shoal-ladspa -- --ignored --test-threads=1
```

Keep [historical failures and dependencies](../milestones/owner-preview.md#risks-accepted-only-within-this-envelope), including #5667, #5672, #5673, the dependency-registration case, transient churn and the original synchronous stall failure. No claim of general scheduling isolation or final live acceptance.

For a future reviewed rebuild, use a fresh output tree. The builder expects the confirmed device selector in `SHOAL_CLARETT` (the local template's capture hardware device field), the original main-archy project, trusted roots and the installed plugins. `scripts/build-owner-preview tools` generates both documents and the private tools. After inspecting and validating the template, `scripts/build-owner-preview pin REVIEWED_SHA256` embeds that exact document. Rehearsal uses the M0 toolchain, the D5 prepared speech file and the retained private edges build for fault instrumentation. Do not publish the personalised release or reuse its verdict for a rebuild.
