# M3 D3a · Create and open racks

20 December 2026 · [Approved checks](../milestones/M3-D3.md#d3a--create-and-open--r0103-r06-r09) · [Owner walkthrough](../rack-workspace.md) · [Wayland transcript](M3-D3a/wayland.txt)

**D3a graphical checks passed. D3a accepted by owner.** Processing was read-only at this checkpoint. All rack workers remain forcibly muted. Live continuity remains failed.

[![Matrix showing its saved plan and selected built-in sum](M3-D3a/stage.png)](M3-D3a/stage.png)

## Implementation

- `27fc2773` · R01–03, R09. The boundary dialog in `src/gui/boundary.rs` starts with a focused name and Stereo. Custom counts are independent. Advanced exposes the declaration fields, with the same channel colours as `canvas.rs`. Preset drafts stay local to the dialog. No new preset field or session migration. The patchbay selects the saved definition once it appears in manager state.
- `6caefa44` · R06, R08–10. `src/gui/mixer.rs`, the app frame and navigation modules provide in-window drill-down. The graph workspace stays in memory and receives no mixer gestures. The subscription continues. Focus uses durable identities inside the rack. A stale view keeps the last snapshot for inspection. Only the existing external declaration editor can change configuration here. No changes to the service, IPC contract, renderer or worker.
- `7696f631` · [D3a test](../../tests/m3/d3a.py) and [D2 regression](../../tests/m3/d2.py). The D2 driver now chooses Mono explicitly, opens Advanced for detailed edits and waits for the resized dialog before clicking. Original management assertions remain.

## Creation and inspection

| Exercise | Observed |
| --- | --- |
| [Stereo default](M3-D3a/stereo.png) and Mono | Left and Right with FL and FR on both sides, or Input and Output. Only the short form was needed. |
| [Custom](M3-D3a/custom.png) | 1×2, 2×1, undesignated 2×2 and 3×2. Duplicate labels survived a cancelled shrink and a round trip through Mono. D2 also covered repeated AUX0, stopped reordering, retained keys and fresh identities for replacement ports. |
| [64×64](M3-D3a/large.png) | Both increment actions disabled at 64. Separate imports with a 65th input or output failed with Limit and created no session. |
| [Sparse reopen](M3-D3a/sparse.png) | A prepared saved copy retained the full plans. Input 1 × 0 remained distinct from unmapped outputs. End selected the last input and output by UUID and brought the −0.25 send into view. |
| Empty session | Seven definition saves. No automatic links, sends, dry sources or unmute. A [removed definition](M3-D3a/removed.png) returned to the graph with an explanation. |
| [Stopped viewer](M3-D3a/stopped.png) and [bound editor](M3-D3a/mixer.png) | Same saved processing, no viewer edit action. Gain and Mix stages keep their original order and source references. The inspector shows targets and unavailable telemetry. |

## Navigation and recovery

The editor moved a card and kept the layout unsaved. Each of 25 double-click and 25 inspector round trips opened the exact Matrix UUID. Each return checked camera, selected nodes and links, port, positions, session UI state and submission counter. Delete, undo, Ctrl+S, search and fit inside the mixer left that state intact. Session bytes, revision, worker IDs, PIDs, generations, bindings and link records were unchanged. Zero observed link events. A separate viewer remained attached.

The 25 double-click trips took 4.805 s and 25 Open rack trips took 5.233 s. The averages of 192 and 209 ms include every scripted pointer event, frame wait and return gesture. They are end-to-end test times, including the extra shortcut checks on the first trip in each set.

A second case checked port double-clicks, modified clicks and the context menu. [Worker loss](M3-D3a/failure.png) left the saved rack open and reported quarantine. Explicit restart advanced the generation and preserved the selected processor. Returning dropped the retired live selection. Cancelling External ports kept the workspace open. [Manager disconnection](M3-D3a/stale.png) revoked editing and marked the plan stale.

## Display evidence

Original grim captures from headless Sway with software GL. The compositor ran at scale 1, with matching logical and physical output dimensions. The increased setting is the application's 120% zoom. Long labels truncate in compact cells, with full text on hover and in inspection. The output list scrolls separately from the matrix. Hyprland ergonomics remain for owner review.

| Output and interface zoom | Short form | Advanced | Workspace |
| --- | --- | --- | --- |
| 1920×1080, 100% | [Stereo](M3-D3a/stereo.png) | [Custom](M3-D3a/custom.png) | [Mixer](M3-D3a/mixer.png) |
| 1920×1080, 120% | [Stereo](M3-D3a/create-1920-1.20.png) | [Labels](M3-D3a/advanced-1920-1.20.png) | [Mixer](M3-D3a/stereo-1920-1.20.png) |
| 3840×2160, 100% | [Stereo](M3-D3a/create-3840-1.00.png) | [Labels](M3-D3a/advanced-3840-1.00.png) | [Mixer](M3-D3a/stereo-3840-1.00.png) |
| 3840×2160, 120% | [Stereo](M3-D3a/create-3840-1.20.png) | [Labels](M3-D3a/advanced-3840-1.20.png) | [Mixer](M3-D3a/stereo-3840-1.20.png) |

## Regression evidence and limitations

- Format, Black, Clippy with warnings denied and Rust tests passed. Overlapping configurations passed 24 without defaults, 51 with service, 54 with GUI and 54 with all features. All 14 offline A release tests passed.
- M0 inventory, M1 display and temporary patching, M2 canvas, sessions, documents and managed GUI passed. M1 release input checks hit 87 distinct ports. Baseline 980 samples measured 30.39/37.71/48.29 ms p50/p95/max. Dense 900 samples measured 32.76/38.32/46.53 ms. Both had zero idle frames in five seconds. These are UI timings during regression work.
- M2 service cases passed across split runs. The controlled gap test timed out twice at the three-second CLI wait during concurrent runs. The isolated original case passed with the expected exit code and exact resync in 36.49 ms. The earlier timeouts remain unexplained. No timeout or assertion changes.
- C1 private, C2, C3 muted, C4 and D1 passed. The private WirePlumber variation retains the **blocked App0 monitor** case waiting for monitor_FL. All five D2 cases passed. Five forced recoveries restored one link each in 342.96–378.18 ms. The release starter opened, reopened and loaded the sample. Regressions ran throughout development. D2 and the focused D3a checks used the final GUI build.
- During development a fast return followed by another double-click could be classified by egui as a triple-click. Opening now requires two eligible same-node releases and handles both classifications. Colour indicators are painted circles after a font rendered boxes. Early automated field clicks during dialog resizing missed their targets. The driver waits for the modal transition. An early whole-worker comparison included advancing control and callback counters. The final comparison checks stable worker and graph fields and reports changing counters separately.

## Reproduction

From the repository root with the existing private Wayland fixture dependencies, run the focused suites sequentially.

```bash
cargo build --locked --features gui-qa,service-qa
scripts/build-muted-worker --qa
export SHOAL_SERVICE_CLI="$PWD/target/debug/shoal"
python -Bu tests/m3/d3a.py
python -Bu tests/m3/d2.py
black --check tests/m3/d2.py tests/m3/d3a.py
```

See [D1 regression commands](M3-D1.md#reproduction-and-regressions) and [D2 policy checks](M3-D2.md#tests-and-limitations). The separate M2 reruns used `python -Bu tests/m2/service.py failure crash creation confirmation deletion compensation divergence policy` and `python -Bu tests/m2/service.py ipc`. The tests used separate QA binary copies when builds overlapped.

**Held separately.** No M2 non-silent audio, B live experiments, C3 signal mode or D5. No change to the original churn anomaly, activation failure, termination-boundary observation, unexplained clock discontinuity, latched silence or PipeWire #5667. No upstream work. Processing control, map editing and later signal evidence remain deferred. Stop before D3b.
