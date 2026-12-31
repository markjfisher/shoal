# M1 Slice 2 · Read-only interaction

17 December 2026 · [Approved specification](../milestones/M1.md#slice-2--navigation-and-layout) · [Run log](M1-slice-2/results.txt) · [Controls](../walkthroughs.md#navigate-and-inspect)

**Automated checks passed. Owner usability review is pending.** The custom egui canvas retains the existing colour scheme and card layout. Shoal observes the server and edits only local view state. All tests used private PipeWire sockets. No application routing commands, service, DSP, hosting, racks or new dependencies were introduced.

[![A selected Games input with its two observed contributors and inspector](M1-slice-2/inspector.png)](M1-slice-2/inspector.png)

## Try it on the desktop

From a terminal in the normal Wayland session, run

```sh
cargo run --release --locked --features gui -- --remote "$XDG_RUNTIME_DIR/pipewire-0" --gui
```

Substitute the absolute socket path if needed. For the synthetic graph use [the starter](../walkthroughs.md#try-shoal-with-a-private-server). The desktop test of Slice 1 established the visual direction. Slice 2 still needs an owner assessment on Hyprland at both display sizes.

For an unassisted first pass, try locating a physical channel and virtual monitor, distinguishing duplicate labels, tracing both AUX0 destinations on the fixture and arranging three nodes together. Zoom, search, undo and return to the overview. Please record completion, errors, help needed and readability on each display. On the desktop, check the Clarett and application names in particular. Review the wheel sensitivity, selection feedback and space taken by the inspector before authorizing Slice 3. The two patching tasks in the M1 exit test remain deferred.

## R01 and R09 · Automated results

| Check | Observation |
|---|---|
| Initial geometry | All 231 node pairs clear. At 100%, pin rows are 24 logical points apart. Separate left and right regions include a 20×20 square about each pin. The offline test samples all integer points in those squares on three adjacent rows. Below 20/24 scale, hit testing returns nodes only. Double-click or centre to enlarge. |
| Camera | Ten zoom-in/out and pan cycles, 20 zoom samples. Largest pointer anchor error 0.000130 logical points against 2 allowed. Ten 5×3 pans produced a 50×30 offset. |
| Layout | Escape restored the original coordinates. Three selected applications moved together by 165×20 screen points at 198.36%. Undo and redo restored the expected positions. Maximum world coordinate error 0.0000071 points or less against 1 allowed, including resize and all 25 add, link, rename, unlink and remove steps. |
| Identity | Replacing a selected node during a drag cancelled movement. Reusing its global ID inherited neither selection nor history. Reordered ports and distinct links on the same pair still passed the Slice 1 test. |
| Ports and search | **87/87** correct at 100% after centring each parent, using independent fixture IDs and direction/local ordering. Search for “Test endpoint” yielded 21 matching nodes. Enter selected capture #14 and clicking the next result selected null_sink #21. A no-match search left the selection intact. Returned to fit all. |
| Tracing | Painted highlights matched AUX0 #18 to #72 and #77 and Games FL #27 from #94 and #19. Clicking the first Games peer navigated to a verified contributor. |
| Read-only audit | Exactly five node, twenty port and five link additions and corresponding removals from the scripted controller. Zero non-client lifecycle changes during either benchmark. Independent pw-dump and pw-link checks matched baseline after each run. |

### Release frame latency

Native Wayland in private headless Sway, XWayland disabled, scale 1, pixman compositor, Mesa software OpenGL and eframe 0.38.1 glow. Arch Linux x86-64 on the owner's AMD Ryzen 9 7900X. Outputs at 1920×1080, 2560×1440 and 3840×2160 have equal pixel and logical dimensions. Both latency runs used 3840×2160.

| Replay | Seconds | Samples | p50 ms | p95 ms | Max ms | Idle paints / 5 s |
|---|---:|---:|---:|---:|---:|---:|
| [M0 · 22 nodes, 87 ports, 16 links](M1-slice-2/baseline.json) | 30.213 | 1224 | 24.494 | 26.164 | 32.083 | 0 |
| [Dense · 110 nodes, 435 ports, 80 links](M1-slice-2/dense.json) | 30.306 | 1080 | 27.784 | 29.631 | 31.572 | 0 |

The baseline uses the live isolated M0 graph. The dense replay remaps five copies of the validated snapshot in memory with distinct node, port, device, link and serial values. It exercises rendering and navigation without loading the server. The QA driver sends one event at a time, including pointer movement, wheel zoom, middle-button panning and Shift-selection. After two warm-up cycles it measures from the driver's monotonic timestamp before input submission through receipt of the matching end-of-paint GL callback. This includes pipe and telemetry overhead. The callback runs before swap. Physical input, GPU presentation and monitor latency remain unmeasured. Idle counts start after one settling second. Both runs met p95 ≤100 ms and max ≤500 ms.

## Graphical evidence

Times are seconds from driver startup, rounded after capture. Unless indicated, generation 1 shows one Device, 22 Nodes, 87 Ports and 16 Links. All images are actual grim captures. Open at original size for label checks.

| Time | Revision | Expected and observed |
|---|---:|---|
| 0.601, 1.256, 2.023 | 2 | Fit on [1920×1080](M1-slice-2/overview.png), [2560×1440](M1-slice-2/desktop.png) and [3840×2160](M1-slice-2/large.png) at 88%, 125% and 198% respectively. |
| 2.458, 4.043 | 2 | [Wheel zoom](M1-slice-2/zoom.png) to 230% and [accumulated pan](M1-slice-2/pan.png) at the original scale. |
| 4.701 | 2 | [Group move at 4K](M1-slice-2/group.png) with three selected headers and highlighted peers. |
| 5.484, 5.900 | 7, 10 | [Temporary sink and link](M1-slice-2/arrival.png) at 23/91/17 after resizing to 1080p. [Removal](M1-slice-2/restored.png) restored baseline, retaining group positions. |
| 7.291, 7.577 | 43 | [AUX fan-out](M1-slice-2/fanout.png) and [shared input](M1-slice-2/inspector.png) after five cycles. |
| 7.929, 8.196 | 43 | [Duplicate results](M1-slice-2/search.png) and [centred hardware details](M1-slice-2/focused.png). |
| Separate runs | 2 | [Dense 4K overview](M1-slice-2/dense.png) at 39% with the zoom-to-node hint and [recovered 4K baseline](M1-slice-2/recovered.png) after three retries, generation 4. |
| Regression | 149 | [Server lost](M1-slice-2/disconnected.png) during a stalled consumer, stale state marked and Retry available. |

## Implementation and limits

- `9bdf4090` adds toolkit-independent session state in `src/workspace.rs`, uses existing layout geometry in `src/graph.rs` and registers the module in `src/main.rs`. The camera is separate from world positions. Runtime generation and binding tokens key selection, layout and up to 100 undo entries. Reconnection creates fresh state.
- `src/gui/navigation.rs` handles gestures, search and inspection. `src/gui/canvas.rs` draws the view and highlights. `src/gui/mod.rs` owns navigation alongside the latest confirmed snapshot. `src/gui/qa.rs` provides opt-in synthetic input and paint measurements under gui-qa. The observer, inventory and bounded feed are unchanged.
- `64bbd1a5` adds [the isolated interaction driver](../../tests/m1/interactions.py). This reporting commit updates README.md, PROJECT.md and the M1 specification and adds this report and evidence.
- A unique description is preferred. Duplicate descriptions fall back to device context or a cleaned node name. The inspector preserves raw names, IDs and serials. Device descriptions and channel metadata can be absent. At dense overview scales use search or enlarge a node for full text.
- New arrivals try the existing layout suggestion and move down past occupied positions. They can land off screen. Fit all preserves placement. Reset recomputes it. Manual overlap and growth of an existing card can obscure neighbours. Automatic reflow and persistent layout remain out of scope.
- During development the initial camera could retain the pre-maximize viewport. The camera now refits on resize until manually navigated. Two new offline fixtures initially omitted required node state. Supplying valid state resolved those failures without changing validation.

## Regression and reproduction

The original CLI suite passed 10 snapshots, 25 changes and all failure checks. Slice 1 passed 10 cold launches (maximum 223.746 ms), 25 updates (maximum 32.378 ms), incomplete topology, backpressure, loss and three retries. Known optional SPA parameter diagnostics totalled 52 and 178 respectively. All 10 default and 14 all-feature unit tests passed. Formatting, strict lint and locked builds passed.

Use the existing [Slice 1 environment](M1-slice-1.md#reproduction-and-limitations) including Sway, grim and wtype. Run sequentially from the repository root because builds share executable paths. Captures and raw timing arrays are written to target/m1-slice2.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
python -B tests/m0/check.py
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked --all-features
cargo build --locked --features gui-qa
python -B tests/m1/check.py
cargo build --locked --features gui
cargo build --release --locked --features gui-qa
python -B tests/m1/interactions.py check
python -B tests/m1/interactions.py baseline
python -B tests/m1/interactions.py dense
cargo build --release --locked --features gui
```
