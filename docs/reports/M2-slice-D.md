# M2 Slice D · Managed patchbay

19 December 2026 · Slice D and M2 formally accepted

[Private Hyprland walkthrough](../managed.md) · [Test results](M2-slice-D/results.txt) · [Approval criteria](../milestones/M2.md#d--owner-workflow)

**D1 and D2 passed on isolated PipeWire. D3 passed all five owner tasks on Hyprland.** No desktop routing, deployment, unattended startup, deferred UI work or M3 implementation was performed.

![Managed wire with confirmed endpoints and independent disconnect actions](M2-slice-D/managed.png)

## What changed

| Commit | Files and scope |
| --- | --- |
| `45f2a252` | README, charter, milestone and service docs record C acceptance and the missing-feature CLI defect |
| `7a16d4e4` | Graph, model, patch plans, service canvas/IPC/manager and session store carry exact topology and serialize durable edits |
| `b04db4bf` | Cargo features, main, GUI app, managed client, patchbay, canvas, navigation/menu and sessions integrate attachment |
| `bc43a5ce` | M0 private daemon and fixture, M2 audio driver and native tone probe |
| `3c75edbf` | QA worker delay, M1 interaction/patch and M2 gesture, canvas and document tests |
| `c17322d3` | Feed phase and GUI client reject incomplete projections and distinguish pending confirmations from pauses |

**R08 and R13.** The service remains independently buildable. The GUI feature now includes service support in the same binary. Only explicit attachment subscribes. An attached window opens no PipeWire client and holds no link proxies. It checks numbered full snapshots on a reader thread, retaining the latest for painting. Disconnect invalidates editing. Retry rebuilds the subscription and clears transient selection and grants. The user can inspect ongoing management without enabling edits. The [IPC reference](../service.md#attached-clients) covers the extensions.

**R02 and R03.** The window sends the reviewed plan with the service's internal preconditions. The authority revalidates ownership, direction, exact incarnation, permissions, feedback, port evidence and stereo membership. Additional stable selectors have no implicit layout position. New routes are staged disabled and enabled together after confirmation. The service deletes each saved intent before releasing its exact owned link. A reviewed batch preflights the whole set, checks each remaining target and stops on uncertainty. Earlier confirmed removals stand. No service action grants ownership of another application's proxy.

**R09.** The same canvas handles both lifetimes. Saving a layout uses the service writer and layout-only validation. Route changes preserve local unsaved positions and bookmarks. Another client's layout change blocks a stale local save until discarded. Camera state stays local. Switching sessions requires leaving the attachment. The sample dry-run now uses the service CLI's unresolved exit 1 in GUI builds.

## D1 · Workflow and failures

The Wayland driver used real egui input, a separately running manager, isolated XDG storage, an independently verified server PID and socket, PipeWire dumps, session JSON and synchronous server event history. All ten managed cases passed. No unintended link operations, external link losses or default changes were observed.

| Ten cycles each | Median creation | Maximum creation | Median removal | Maximum removal |
| --- | ---: | ---: | ---: | ---: |
| Single | 78.95 ms | 80.38 ms | 143.02 ms | 144.04 ms |
| FL and FR | 80.27 ms | 111.44 ms | 158.51 ms | 159.59 ms |

These debug measurements include input injection and polling through the painted result. Creation starts at release. Removal includes simulated button interaction, starting at the final confirmation for a pair. They measure control responsiveness.

- Both lifetimes exercised FL to FR and FR to FL as single gestures, compatible then invalid hover, empty cancellation, duplicate drops, fan-in/out and independent removal. In managed mode, a stale drag issued no command. Three contributors including hardware AUX were removed by one guarded batch. Cancelling review left them intact.
- [An external left leg](M2-slice-D/external.png) survived completion of the right leg. Only the right route was saved. Explicit management of the left match saved intent without ownership. Delete remained protected and forgetting it kept the link. [Additional contributors](M2-slice-D/mix.png) preserved existing link serials.
- A QA-supplied invalid second port caused real factory rejection. [Rollback](M2-slice-D/rollback.png) removed the newly created left link, preserved an existing left link in a separate trial and left unconfirmed intent paused. Failed compensation residuals are covered by controlled worker tests.
- A [six-second proxy acknowledgement delay](M2-slice-D/late.png) exceeded the five-second watchdog. Editing was revoked. Observed topology remained visible and the eventual confirmation committed the original operation exactly once. A separate [silent server](M2-slice-D/unknown.png) hit the observer's earlier timeout. After retry the manager was inactive with retained paused intent, zero link events and one submission.
- On [service disconnection](M2-slice-D/offline.png) the window showed a stale graph. After [restart and explicit activation](M2-slice-D/restart.png) a late endpoint produced one creation. A different externally removed route stayed paused until Resume. Forget then removed its intent and link. A second client saving a layout and pausing a route could not be overwritten by the first client's stale draft.
- Temporary links expired after normal close, kill and loss of connection in 186.95, 70.98 and 80.77 ms respectively. All 18 C scenarios passed, including conflicting policy and over 30 seconds of divergence on each daemon. As in C, isolated WirePlumber removed the initial fixture links before management and issued six warnings. The policy test covers the settled synthetic graph.

## D2 · Measured audio continuity

The opt-in private fixture adds a software driver and two native PipeWire filter nodes. The producer emits half-scale sine waves with periods of 97 and 61 samples (approximately 494.85 and 786.89 Hz). The receiver checks every float against its channel's expected graph-clock phase within 0.000001. A missing buffer, swapped channel, unexpected phase or silence fails the comparison. Separate checks cover consecutive block positions, wall duration, rate, quantum, link tokens and serials, server lifecycle events and server-side node xrun callbacks. The probe is confined to tests.

A release build with QA input support ran a clean control followed by a GUI churn interval on the same active links. There were 16 background fixture links and two managed signal links. The first GUI aligned three nodes and saved the microphone fan-out view. Six fresh windows recalled it after alternating normal compositor closes and SIGKILL. Each verified the two owned links and started with editing disabled. Four normal closes and three kills completed. See [recalled view](M2-slice-D/audio-recall.png) and [live route inspection](M2-slice-D/audio-routes.png).

| Measure | Clean control | GUI churn |
| --- | ---: | ---: |
| Elapsed | 60.118 s | 60.117 s |
| Rate and quantum | 48,000 Hz / 1,024 frames | 48,000 Hz / 1,024 frames |
| Blocks received | 2,818 | 2,818 |
| Samples per channel | 2,885,632 | 2,885,632 |
| Clock gaps / left errors / right errors | 0 / 0 / 0 | 0 / 0 / 0 |
| New xruns / link events | 0 / 0 | 0 / 0 |
| Service CPU, one core | 0.183% | 0.166% |
| Service RSS at end | 9,244 kB | 9,824 kB |

The two managed links retained IDs 152 and 153, bindings 134 and 135 and serials 170 and 171 in generation 1. Individual software-rendered GUI processes used 1.97–2.38 CPU seconds each through the pre-close sample, including startup and scripted input. Their sampled RSS ranged from 177,268 to 188,488 kB. CPU uses /proc process tick deltas. Memory uses VmRSS. These single-run differences do not establish a CPU saving.

This demonstrates continuity at the synthetic receiver across GUI lifetimes. It does not measure physical device latency or promise continuity through service or server death. The audio run preceded the final defensive GUI phase check and pending label change. The managed workflow suite was repeated with both changes.

## D3 · Wayland evidence and outstanding acceptance

Actual Sway headless frames, scale 1, software GL and pixman. Times are seconds from each window's driver start, including screenshot delay. These are separate GUI lifetimes and scenarios.

| Window | Timed evidence |
| --- | --- |
| Original at 1920×1080 | [0.763 preview](M2-slice-D/preview.png), [2.406 paired hover](M2-slice-D/stereo.png), [2.888 inspection](M2-slice-D/managed.png), [3.765 divergence](M2-slice-D/divergence.png) |
| Resized | [4.814 at 2560×1440](M2-slice-D/medium.png), [5.643 at 3840×2160](M2-slice-D/desktop.png) |
| Relaunched at 1920×1080 | [0.714 reconnect](M2-slice-D/reconnect.png), [1.275 marquee](M2-slice-D/marquee.png), [1.618 menu](M2-slice-D/menu.png), [1.979 undo](M2-slice-D/undo.png), [2.424 deletion review](M2-slice-D/batch.png), [3.172 bookmark](M2-slice-D/bookmark.png) |

The owner confirmed **5/5 [acceptance tasks](../managed.md#five-owner-checks) passed on Hyprland** and formally accepted Slice D and M2. Owner testing also confirmed live updates across concurrent editing and viewing windows, whole-set refusal for mixed managed and external links, successful batch deletion of eligible managed links, persistent divergence after external removal without automatic reconnection, and explicit Resume restoring the intended link. The [additional usability items](../history/ui-review.md#deferred-at-m2-acceptance) are deferred. This sign-off does not establish compatibility with every hardware or policy configuration.

## Regression and reproduction

Omarchy on Arch x86-64, Ryzen 9 7900X, Rust 1.98.1 and PipeWire 1.6.12. Run at repository root with the [fixture prerequisites](../walkthroughs.md#build-and-test), Sway, grim, WirePlumber and private D-Bus support. Do not disable Python assertions. These equivalent commands use the build outputs directly. During parallel tests individual drivers used copies of the indicated binaries.

```bash
cargo fmt --check
for features in "--no-default-features" "--features gui" "--features service" "--all-features"; do
  cargo clippy --locked $features --all-targets -- -D warnings
  cargo test --locked $features
done
cargo build --locked
python -Bu tests/m0/check.py
cargo build --locked --features gui-qa
for suite in m1/check m1/patch m2/canvas m2/sessions m2/documents; do
  python -Bu "tests/$suite.py"
done
cargo build --locked --features gui-qa,service-qa
python -Bu tests/m2/service.py
python -Bu tests/m2/managed.py
cargo build --locked --release --features gui-qa
for mode in check baseline dense; do python -Bu tests/m1/interactions.py "$mode"; done
python -Bu tests/m2/audio.py
cargo build --locked --release --features gui
```

Formatting and strict lint passed. Rust tests passed 10 core, 33 GUI, 30 service, 33 all features. Inventory, GUI observation, all nine temporary patch scenarios, canvas, session and document tests passed. The existing interaction suite hit 87 distinct ports. Concurrent 30 s baseline and dense 4K runs measured p50/p95/max of 29.23/36.57/45.82 ms over 1,000 samples and 35.04/43.58/56.19 ms over 840 samples. Both had zero idle frames in five seconds.

One canvas regression attempt missed the next drag immediately after batch removal. Its driver could accept the preceding result. The test now allows the idle transition to settle, checks the new submission number and requires exactly one owned link. Three consecutive runs passed. The B preview test now explicitly checks exit 1 and its original plan content. The first silent-server experiment expected late success. The earlier observation deadline made that expectation incorrect, so separate tests verify uncertain disconnection and late confirmation.

The 4 MiB IPC frame ceiling also applies to combined graph and document snapshots. Large valid offline sessions can exceed this and fail attachment explicitly. Explicit layout save waits for the service reply and can delay the window on slow storage. Automatic activation, direct external disconnection and the separate UI backlog remain deferred. The missing-feature CLI usage issue is [recorded](../service.md#cli-usability-backlog). M3 requires a separately approved specification.
