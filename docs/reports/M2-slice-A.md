# M2 Slice A · Canvas selection and editing

**Formally accepted after owner testing.** The owner confirmed marquee selection, middle pan, alignment, filters and guarded deletion. The following evidence records the 18 December run. [Approved scope](../milestones/M2.md#a--canvas-contract) · [Run evidence](M2-slice-A/results.txt) · [Private fixture instructions](#owner-test)

Selections now include live nodes and observed connections. Layout editing works in read-only mode. Delete requires explicit temporary patching and an eligible selection. The M1 connection owns every temporary link it creates. Exiting or losing the connection releases those links. No persistence, service or other Slice B work has begun.

[![A left drag across the middle of eight cables selects them without selecting their nodes](M2-slice-A/marquee.png)](M2-slice-A/marquee.png)

## Acceptance evidence

| Gate | Result |
| --- | --- |
| A1 · R01, R09 | The private Wayland driver checked all four marquee directions with replace, add, toggle and subtract at 87.7%, 124.6% and 198.4%. The full box selected 22 nodes and 16 external links. A narrow box hit exposed segments alone. An external wire remained inspectable through a cancelled middle pan. |
| A1 · Identity and overlap | Offline tests checked crossed and coincident paths, hidden wires, fully covered bodies, curve bounding-box misses, primary fallback and raising overlapping nodes. In 25 synthetic egui cycles a new coincident wire stayed out of an in-progress selection and a recycled global ID never inherited its predecessor’s membership. Focus loss cancelled the box. M1 also exercised 25 real fixture changes. |
| A2 · R09 | Five nodes of different heights, a fixed bystander and a mixed selection exercised all six alignments and both distribution axes. Exact alignment, unchanged other axis and bystander, gap difference under 0.001 world units, stable ties, negative-gap refusal, undo/redo, 100-entry eviction and stale whole-edit rejection passed. The GUI aligned three nodes and undid and redid the edit. Navigation, filters and layout produced zero routing submissions and zero non-client lifecycle changes. |
| A3 · R02 | Read-only, mixed kinds, external ownership, search focus, held Delete, cancellation and stale review produced no routing submission. All four explicit selection operations passed. Only three of 19 links were removable. One reviewed batch removed all three, including two contributors to the same input, in three independently confirmed releases. One additional link was removed directly with Delete. Closing normally, killing the GUI and severing its PipeWire connection released temporary links in 205.3, 82.8 and 91.2 ms respectively. |
| A3 · Failure handling | A fixture node arrival invalidated a review before confirmation. Offline worker tests removed authority before release two and simulated a timeout. Later links stayed untouched, with no automatic repair. The real M1 fixture rejected a stereo second leg, verified rollback of a new first leg and retained a pre-existing first leg. |
| A4 · R09 | Both 30 s release runs passed the 100 ms p95 and 500 ms maximum gates. See below. |

**Safety audit.** All automated graph changes used disposable PipeWire servers. The Slice A controller audited three creations, its deliberate temporary node and four-port arrival/removal, three removals and one further create/remove cycle. All original links, identities, metadata and fixture configuration survived. PipeWire left the used Recorder sink idle after starting suspended. The final comparison permits that specific state transition. Production routing was untouched.

**Regression results.** Formatting, strict Clippy, default tests (10), all-feature tests (25), M0 inventory, M1 graphical inventory, M1 interactions and all eight M1 patch modes passed, with two repeated observation intervals. On the final regression run the independent pw-dump monitor reported “no global 142” for the first leg already removed by compensation. The strict check rejected that interval. The failure case passed on a fresh private fixture with the same checks. A separate M1 inventory run reported “no global 147” during churn and passed on a fresh private server. Both failed observations and retries are retained. Neither error was added to the warning allowlist. Permission loss, delayed removal and failed compensation are controlled fault tests. No claim is made about a real hardware unplug during batch removal.

## Interaction measurements

Omarchy x86-64, Ryzen 9 7900X, Rust 1.98.1, PipeWire 1.6.12, headless Sway 1.12, scale 1, pixman compositor and forced software GL. The release driver timed event injection through the egui paint callback before buffer swap at 3840×2160. Each loop included pointer zoom, middle pan, modifier click, marquee preview and release, group move and undo. Two warm-up loops preceded sampling. Other isolated regression tests ran concurrently. One dense run was interrupted by process termination (exit 143). Its abandoned private runtime and display directories were removed after verifying the sockets were inactive. Only complete runs are scored. These values measure the test harness and paint path. They exclude display scanout.

| Graph | Seconds | Events | p50 ms | p95 ms | Max ms | Idle frames / 5 s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Live fixture · 22 nodes, 87 ports, 16 links | 30.08 | 1,060 | 28.09 | 31.87 | 37.72 | 0 |
| Dense replay · 110 nodes, 435 ports, 80 links | 30.07 | 960 | 30.57 | 36.07 | 56.66 | 0 |

[Baseline samples](M2-slice-A/baseline.json) · [Dense samples](M2-slice-A/dense.json). The dense replay duplicates the observed data five times in memory. No extra objects are created on the server.

Ten zoom cycles had a maximum pointer-anchor error of 0.00013 logical points. The maximum position error across movement, undo/redo, resize and 25 fixture changes was 0.0000071 world units or less. All 87 port targets passed.

## Screenshots

The [marquee](M2-slice-A/marquee.png), [mixed selection](M2-slice-A/selection.png) and [alignment menu](M2-slice-A/align.png) show the 16-link baseline at revision 2. The [protected selection](M2-slice-A/filter.png) and [three-link review](M2-slice-A/review.png) show revision 8 with three additional temporary links. [2560×1440](M2-slice-A/box-2560.png) and [3840×2160](M2-slice-A/box-3840.png) show full-canvas selection. Captures are actual headless Wayland frames. Owner readability and input feel on Hyprland remain pending. The tests sample the specified interactions across automation and geometry tests. They do not exhaust every gesture, modifier, occlusion and live event ordering in combination.

## Owner test

1. In terminal 1 run `./scripts/start-fixture` from the repository. In terminal 2 use the **fresh export and GUI command printed by that starter**. Verify **shoal-m0** and 16 links. Keep any desktop instance read-only.
2. Middle-drag over a pin to pan. Left-drag across cables between columns, then across nodes. Shift adds, Ctrl toggles, Ctrl+Shift subtracts. Try Escape mid-drag. Right-click the background to keep the selection. Try all four filters and inspect a baseline connection.
3. Select App0, Games sink and Recorder sink. Right-click the desired anchor, align their tops, then distribute horizontally. Try Ctrl+Z and Ctrl+Shift+Z. Restore the layout with Home. The link count should still be 16.
4. Enable temporary patching for the private socket. Turn Stereo on. Hover Games monitor_FL over Recorder playback_FR for one preview, then over playback_FL for two. Drop on FL. Expect 18 links.
5. Box-select the graph, then use **Select connections only**. Delete should refuse all 18. Use **Select removable connections only**. Press Delete and cancel the two-link review. Verify both remain. Use the context menu to disconnect the pair and confirm once. Expect 16 links. Repeat with a single selected temporary link to check independent deletion.
6. Close Shoal, then stop terminal 1 with Ctrl+C. Report any unexpected selection, accidental routing, difficult hit targets or unreadable labels. Stop for review before Slice B.

## Scope and reproduction

- `fc74bf8b` updates PROJECT.md and the M2 specification with the approved decisions, including eventual unattended restoration.
- `1f035eb2` extends src/patch planning, serial worker checks and fault tests.
- `7ef0cc5a` changes src/workspace and src/gui canvas, navigation and patchbay code. Selection and box geometry are toolkit-independent. Node bodies use rectangular bounds, cable tests use flattened strokes and exclude highlight halos. Layout remains session-local. Any observed revision change dismisses an open selection menu or pending review conservatively.
- `a5fede90` updates src/gui/qa.rs, tests/m1/interactions.py and tests/m2/canvas.py. Use the combined revision for the QA build.
- This report, captured evidence, README and status links accompany the review. No new dependencies.

Run from the repository root with the [M1 fixture prerequisites](M1-refinement.md). The retained output includes the retries. Build the debug QA binary after M0, because its test driver uses target/debug/shoal.

```sh
cargo fmt --check
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo clippy --locked --features gui --all-targets -- -D warnings
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked
cargo test --locked --all-features
cargo build --locked
python -Bu tests/m0/check.py
cargo build --locked --features gui-qa
python -Bu tests/m1/check.py
python -Bu tests/m1/patch.py
python -Bu tests/m1/patch.py failure lifetime guards loss pause pause-loss
python -Bu tests/m2/canvas.py
cargo build --locked --release --features gui-qa
python -Bu tests/m1/interactions.py check
python -Bu tests/m1/interactions.py baseline
python -Bu tests/m1/interactions.py dense
cargo build --locked --release --features gui
```
