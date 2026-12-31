# M1 Slice 3 · Temporary audio patching

17 December 2026 · [Approved gates](../milestones/M1.md#slice-3--safe-temporary-audio-links) · [Run log](M1-slice-3/results.txt) · [Private fixture](../walkthroughs.md#try-shoal-with-a-private-server)

**Historical results.** The owner functionally approved this slice on the private fixture. The [interaction refinement](M1-refinement.md) supersedes the confirmation steps below. Shoal starts read-only. Enabling temporary patching applies to one connection. All automated changes were made on disposable M0 servers. The desktop audio graph was never selected for this work. No M2 implementation has started.

[![Stereo preview before either link exists](M1-slice-3/preview.png)](M1-slice-3/preview.png)

## Owner review

In terminal 1, from the repository root, run the starter and keep it open.

```sh
./scripts/start-fixture
```

In terminal 2 copy the printed export for this run, then launch the normal build.

```sh
cargo run --release --locked --features gui -- --remote "${SHOAL_TEST_SOCKET:?Copy the starter export first}" --gui
```

Verify **shoal-m0** and 16 links. Keep desktop windows in read-only mode. For the unassisted review at both display sizes, record completion, errors, help and readability for the five [M1 owner tasks](../milestones/M1.md#evidence-and-owner-review). The first three cover channel and monitor identification, duplicate labels and tracing, then navigation and layout. The final two cover stereo lifetime, removal and a failed leg. The fixture uses synthetic endpoints. The earlier owner desktop checks covered real graph presentation and navigation.

### Guided check

1. Click **Read only**, compare the displayed absolute socket with the starter export and choose **Enable for this connection**. The top bar should read **Temporary · 0**.
2. Drag Games sink **monitor_FL** to Recorder sink **playback_FL**. Check **Stereo pair**. Review both rows. Until you choose **Connect** the graph should still have 16 links. Look for two separate outcomes and a count of 18. Click **Done**.
3. Select the left wire between those nodes. Check the serial, endpoints, link state and lifetime. Choose **Review disconnection**, check **Stereo pair** again, then **Disconnect**. Verify both links disappear and 16 remain. If the gap is small, move the nodes apart or inspect the temporary link through its port.
4. Reconnect a pair and try closing the window. Check the count before confirming. Reopening should show read-only mode with 16 links. Returning to read-only alone keeps existing temporary links.
5. For an optional real rejection, close the normal window first. With the **same private fixture** still open, run this test build in terminal 2. The environment setting affects just this process. It submits an invalid right input on leg two.

```sh
case "$SHOAL_TEST_SOCKET" in
  /tmp/shoal-*/shoal-m0)
    SHOAL_TEST_REJECT_RIGHT=1 cargo run --locked --features gui-qa -- --remote "$SHOAL_TEST_SOCKET" --gui
    ;;
  *) echo "Use the socket from scripts/start-fixture" ;;
esac
```

Repeat the stereo connection. Expect the left leg to be rolled back and the right to report an unknown input port. Verify 16 links and zero owned links. Restart the normal build for other tests. Close Shoal and stop the starter with Ctrl+C.

## Boundaries and implementation

- **R02, R03** · `af4126eb` adds src/patch/{mod,native,worker,tests}.rs and integrates the worker via src/main.rs, src/feed.rs and src/observe.rs. The GUI has a single bounded command slot and a separate retained operation status. The worker runs on the observer thread and checks the generation, revision, parent and port binding tokens, permissions, membership and feedback paths. It serializes the two stereo legs and rechecks against the reduced graph. Proxy errors are distinguished from transport failure.
- **R02, R09, R10** · `86c1bec2` updates src/gui/{mod,navigation,canvas,qa}.rs and adds src/gui/patchbay.rs. A dashed draft, preview, pending result and confirmed wires are separate. Hit testing flattens the same cubic used for painting, with a six-point tolerance. Candidates within one point of the best distance trigger a choice. Highlighted wires retain their top layer, underpasses and endpoint rings. The inspector exposes ownership and individual IDs.
- **R12** · `731e85ee` adds [the GUI routing suite](../../tests/m1/patch.py) and prints the GUI launch command in scripts/start-fixture. The reporting commit updates the charter, M1 checkpoint, README and this evidence. No new dependency or schema change.
- The factory receives all four global IDs and explicit `object.linger=false`. A retained creation proxy plus observed identity and endpoints establish ownership. Releasing that proxy is the only application removal path. No registry destroy by global number. The CLI remains observation-only.
- The feedback check treats each visible node as forwarding to all outputs, including monitors. This can reject valid routes. Hidden wiring and a concurrent policy client cannot be ruled out. No atomic stereo guarantee, external removal, route restoration, MIDI mutation, signal-quality measurement, DSP or persistence is claimed. The charter records the M2 navigation ideas separately.

## Measured acceptance

### R02 · Live isolated server

The instrumented debug build ran through the normal egui input path, including the opt-in dialog, cable drag, stereo checkbox, confirmation, wire selection and disconnection. The driver uses synthetic pointer events on native Wayland and receives observations at the GL paint callback. Times include control acquisition, input delivery and receipt of the first painted result with a Done button. The independent reference calls follow that measurement. These are UI confirmation times, unrelated to audio propagation.

| Operation | Completed | Median ms | Maximum ms |
|---|---:|---:|---:|
| Single connect | 10/10 | 98.170 | 120.82 |
| Single remove | 10/10 | 112.345 | 113.49 |
| Stereo connect | 10/10 | 144.155 | 146.48 |
| Stereo remove | 10/10 | 128.680 | 129.79 |

All 40 operations were within 2 s. The fixture starts with 1 Device, 22 Nodes, 87 Ports and 16 Links. For each cycle the only additions were Games monitor FL to Recorder playback FL and, for stereo, FR to FR. The synchronous audit and independent stable pw-dump intervals with pw-link listings checked additions, endpoint pairs, link identity, observed state and exact baseline restoration. An unused sink can change from suspended to idle after routing. Restoration refers to link identities, routes, metadata and configuration. The test does not force nodes back to a prior runtime state.

| Case | Evidence and result |
|---|---|
| Read-only, wrong direction, feedback, stale drag | Private GUI. No request on drag while disabled. Wrong direction, self-monitor return and revision change during drag gave no actionable Connect button. No unexplained link lifecycle events. |
| Fan-out and fan-in | Private GUI. App0 FL retained its original destination and added an unused Recorder input without a contributor prompt. A separate Music input already had a contributor. A disabled confirmation produced no change, explicit approval added one link and duplicate submission added none. |
| External change | Private controller removed the owned link and recreated the same pair. Global ID 142 was reused with serial 409 replacing 401. The replacement was external and Shoal issued no repair. Two nearly coincident external curves required choosing a link. |
| Second leg rejected | Real link-factory error for nonexistent input 4294967294 injected in gui-qa. New left #142 was released and independently absent. On a separate attempt pre-existing left #143 retained its identity and active state. Neither attempt left a new right link. |
| Lost before confirmation | Stopped the private daemon during submission. Pending view stayed at 16 confirmed links and zero owned. Killing the daemon produced an unknown outcome, cleared ownership and disabled patching. |
| Backpressure | With one pending command, pause GUI consumption for 2 s and issue 105 confirmed description changes. First resumed frame at 2021.19 ms showed 17 links and one result, revision delta 54. Repeat with server death after confirmation during the pause gave a disconnected first frame at 2029.22 ms, delta 55. The prior result survived once, then stayed cleared after acknowledgement. |
| Deterministic offline faults | Unit tests exercise denied permissions, MIDI and unknown media, missing and duplicate channels, AUX pairing, self and multi-node cycles, disappearance and replacement, stale revision, missing fan-in consent, repeated submission while busy and before acknowledgement, and duplicate detection. |
| Offline residuals and deadlines | Withhold removal observation during compensation. The result names the link still present until absence is observed. Revoking permission on the second removal leaves that exact link reported present, with no recreation. Advancing the operation clock past 5 s reports unknown and blocks submissions. A late paused observation completes once without a second create. Live timeout and failed compensation were not forced on a healthy server. |

### R03 and R10 · Temporary lifetime

Every trial created two fresh links. The original 16 stayed intact, the daemon remained available, and subsequent processes opened read-only without replay. Each measurement includes independent reference verification and audit. Limit 5 s.

| Termination | Release ms |
|---|---:|
| Normal window close and confirmation | 188.910 |
| SIGKILL of Shoal | 70.541 |
| Explicit destruction of the GUI client on the private daemon while Shoal stayed alive | 81.386 |

The test controller checks the GUI process ID before severing that private client. This action exists only in the isolated test. In a connection failure the GUI cannot independently prove the final server state. It reports an unconfirmed operation as unknown and requires an explicit retry.

## Graphical evidence

Native Wayland, headless Sway at scale 1, pixman compositor, Mesa software OpenGL on the owner's Ryzen 9 7900X. Captures are from grim. Times in seconds are relative to each test GUI process. Each starts at generation 1. Most scenes are 1920×1080. The desktop-size trials use a fixture description change named Update 1.

| Run and time | Revision | Expected and observed |
|---|---:|---|
| Cycles 7.984, 8.372 | 32 | [Dashed drag](M1-slice-3/drag.png) and [two-row preview](M1-slice-3/preview.png) before creation, 16 links. |
| Cycles 8.806, 9.193 | 36 | [Two confirmed results](M1-slice-3/created.png) and [selected wire](M1-slice-3/inspect.png), 18 links. |
| Cycles 18.363 | 92 | [Additional contributor](M1-slice-3/contributors.png) requires explicit consent. |
| Fan-out 1.520 | 9 | [Ambiguous cable choice](M1-slice-3/choice.png) lists both link IDs and endpoints. |
| Rejection 1.236 | 5 | [Second leg failed](M1-slice-3/failed.png), first absent, 16 links restored. |
| Lifetime 1.468 | 6 | [Close confirmation](M1-slice-3/close.png) counts two temporary links. |
| Guards 1.460, 1.938 | 2, 3 | [Feedback refusal](M1-slice-3/feedback.png) and [stale drag](M1-slice-3/stale.png), baseline intact. |
| Guards 2.939, 4.726 | 3, 7 | [2560×1440 preview](M1-slice-3/desktop.png) and [3840×2160 selected wire](M1-slice-3/large.png), 16 then 18 links. |
| Loss 1.166, 1.580 | 2, 3 | [Pending](M1-slice-3/pending.png) then [unknown and stale](M1-slice-3/unknown.png), no fabricated wire. |

## Regression and reproducibility

- Formatting and strict Clippy passed. Default Rust tests passed 10/10 and all-feature tests 20/20. Both GUI configurations and the default CLI built with the existing lockfile. The starter printed a disposable socket and GUI command, then exited cleanly on SIGINT.
- M0 passed 10 snapshots, 25 changes, the independent audit and negative cases. Maximum one-shot time was 4.020 ms. Slice 1 passed 10 cold starts (maximum 189.135 ms), 25 changes (maximum 46.145 ms), incomplete state, backpressure, three retries, transport loss and both timeout checks. The two suites reported 52 and 178 known optional SPA parameter warnings.
- Slice 2 passed all 87 port targets, duplicate search, fan-out, shared inputs, group movement, layout undo/redo and 25 live changes. Release interaction runs use the [same timing method](M1-slice-2.md#release-frame-latency), including two warm-up cycles and 5 s of idle observation. The baseline is a live private fixture. The dense graph is a five-copy projection in memory. These timings exclude physical device and display latency.

| 4K release replay | Samples | p50 ms | p95 ms | Max ms | Idle paints |
|---|---:|---:|---:|---:|---:|
| [22 nodes, 87 ports, 16 links](M1-slice-3/baseline.json) | 1224 | 24.417 | 25.417 | 31.360 | 0 |
| [110 nodes, 435 ports, 80 links](M1-slice-3/dense.json) | 1080 | 27.768 | 29.671 | 31.430 | 0 |

### Failures and limits of evidence

The first permission check incorrectly required writable ports. Independent fixture observations showed node permissions 0710 and port permissions 0510. The implementation checks RWX on nodes and RX on ports. It invokes the link factory and never issues port modification methods. During development, changing the preview size could hide the confirmation button. The dialog now uses the available viewport height with scrolling. An initial invalidation rule also treated a link's own announcement before bind info as transaction failure. Writes pause while incomplete and a dispatched creation awaits a validated observation.

Two strict monitor runs, one Slice 1 and one patch cycle suite, stopped on pw-dump reporting a global already gone (142 and 143 respectively). The cause of the timing race was not conclusively isolated. No diagnostic was suppressed or acceptance check weakened. Both passed on rerun. A shell session also terminated with signal 15 during the pause scenario. Both pause variants were rerun together from fresh fixtures. [Earlier attempts](M1-slice-3/attempts.txt) are kept separately from the scored log. Repeated isolated runs may still encounter the monitor race.

Automated evidence covers synthetic topology and software rendering. The links report PipeWire state. Human judgement on native Hyprland, effectiveness of visual cues and the owner checklist remain open. Stop here for owner review. In particular, evaluate how easily the short stereo wires can be selected and whether confirmation and failure messages are clear before any M2 work.

### Commands

Run from the repository root using the [Slice 1 prerequisites](M1-slice-1.md#reproduction-and-limitations), plus pw-cli and swaymsg. Keep builds sequential because feature combinations share target paths. The routing harness creates its own private server and compositor. Do not supply desktop sockets to it. Each listed patch scenario can also be run separately by passing its name after patch.py.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python -Bu tests/m0/check.py
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked --all-features
cargo build --locked --features gui-qa
python -Bu tests/m1/check.py
python -Bu tests/m1/patch.py
cargo build --locked --features gui
cargo build --release --locked --features gui-qa
python -Bu tests/m1/interactions.py check
python -Bu tests/m1/interactions.py baseline
python -Bu tests/m1/interactions.py dense
cargo build --release --locked --features gui
```
