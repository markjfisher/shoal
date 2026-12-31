# M2 Slice B · Layout recovery and session previews

**18 December 2026 · Persistence provisionally accepted.** The [session refinement report](M2-slice-B-refinement.md) supersedes this initial walkthrough and GUI evidence. [Slice A](M2-slice-A.md) is accepted. This delivery covers [B1–B3](../milestones/M2.md#b--recovery-and-matching) for R03, R09, R12 and R13. No service, managed routing, activation or reconciliation is included. All automated graph changes used private PipeWire servers. The production graph was untouched.

**Result.** All 21 identifiable nodes returned to their exact world coordinates after both a combined application/server restart and a server restart with the window open. Seventeen of the 22 live node IDs changed in the reordered run. The remaining unidentifiable node, midi-dump, lacks `media.class` and is listed as unsaved. The restore planner issued zero routing commands.

[Recorded results](M2-slice-B/results.txt) · [Preview](M2-slice-B/preview.png) · [Named views](M2-slice-B/bookmarks.png) · [Recalled detail](M2-slice-B/recall.png) · [Reopened overview](M2-slice-B/restored.png) · [Close prompt](M2-slice-B/close.png)

![Restored layout on the reordered private graph](M2-slice-B/restored.png)

## Owner walkthrough

1. Run `./scripts/start-fixture` from the repository root. In another terminal at the root, copy the printed `export SHOAL_TEST_SOCKET=...` line. Keep the starter running.
2. Run the following commands in that second terminal. Use an unused session name if you have already tried `review-b`. The temporary XDG directories keep the review separate from your regular files. Keep this terminal open through the restart.

```sh
cargo build --locked --release --features gui
review=$(mktemp -d)
export XDG_DATA_HOME="$review/data" XDG_STATE_HOME="$review/state"
target/release/shoal --validate tests/m2/sessions/v1.json
target/release/shoal --remote "$SHOAL_TEST_SOCKET" --dry-run tests/m2/sessions/v1.json
target/release/shoal --import tests/m2/sessions/v1.json review-b
target/release/shoal --remote "$SHOAL_TEST_SOCKET" --gui
```

3. Leave **Read only** selected. Choose **Sessions** in the footer, enter `review-b` and choose **Open preview**. Expect four of five layout matches, one existing external connection, one proposed, one paused and one waiting. Check that the canvas still shows 16 links. **Open layout** loads positions only.
4. Recall **Game capture**. Move Games and Recorder as a group, pan and zoom, add a named view, then try renaming and replacing it. Review the identity list. Click **Save layout**. Pan elsewhere without saving again and close. Try a second run with an unsaved move to exercise Cancel, Discard or Save.
5. Stop the starter with Ctrl+C, restart it and copy its **new** socket export into the same second terminal. Reopen with the command below. Check the camera, recall both views and compare the node placement. The automated suite also reverses allocation order and exercises Retry on a reused socket.

```sh
target/release/shoal --remote "$SHOAL_TEST_SOCKET" --gui --session review-b
target/release/shoal --export review-b "$review/copy.json"
target/release/shoal --import "$review/copy.json" another-layout
```

6. Open `another-layout` via preview. Expect the same bookmarks and positions, with an independent camera starting at Fit. To try a clean arrangement choose **New** with a fresh name and **Save layout**. Stop the starter and close the second terminal when finished. The review files remain under `$review` until removed.

![Explicit save, named views and route status](M2-slice-B/bookmarks.png)

## Acceptance evidence

| Gate | Checks and results |
| --- | --- |
| B1 · Storage and identity | Ten save/reopen cycles with previous revision checks passed. Export matched the saved document. Import into empty storage matched after normalising UUID and revision. Both node arrival orders, identical descriptions, duplicate selectors, late collisions, changed profile, renamed port, mismatched channel and recycled IDs produced zero false matches in the test cases. A late node recovered (−620, 560) and its position survived removal. |
| B2 · Views | Three named views recalled after relaunch and resize from 1920×1080 to 2560×1440. The overview also survived output scale 1→2→1. Maximum measured centre error <0.000021 logical points and relative zoom error <0.000003%, against ≤1 point and ≤0.1%. The automatic camera restored after a 700 ms wait and survived generation 2. Offline tests covered empty content, blank and duplicate names, rename, replace, delete and zoom clamp. |
| B2 · Isolation | Moving a group and adding views left the session unchanged until Save. Stored routes remained identical after Save. No link events during layout work. The only non-client events in the late-arrival interval were the deliberate node and its four ports arriving and departing. Retry returned read-only. New plus Save on close wrote 21 positions and zero routes. |
| B3 · Validation and recovery | Valid limits passed at 8 MiB, 16,384 items and 4,096 UTF-8 bytes. One over each failed. Unsupported schema, corruption, invalid references, duplicate keys or pairs, nonfinite geometry, competing editor, stale revision and attempted route changes were rejected. Injected ENOSPC at write, file sync, backup, publication and directory sync left complete old or new documents. Uncertain publication blocks further session saves until reopen. |
| B3 · Preview | Two runs against the [v1 fixture](../../tests/m2/sessions/v1.json) gave identical output. XDG file lists, modification times and bytes were unchanged. The independent fixture audit saw no non-client changes. All 16 external links remained, with zero releases. The planner receives topology and ownership information and has no worker command handle. |

**Failure found and fixed.** A corrupt camera initially triggered Fit before Wayland finished configuring the window. The test observed zoom 0.6815 instead of 1.1259. Automatic Fit now follows viewport changes until manual navigation or a valid saved camera takes over. The invalid-camera launch and explicit Fit agreed exactly on rerun. Cancel, discard and save on compositor close also passed.

## Identity, storage and review boundaries

- Runtime IDs and object serials stay in the live model. Matching uses media class plus configured node name for virtual nodes, device serial plus profile and node role for hardware, or application ID plus stream name for applications. Review these fields before saving. Endpoint checks add exact port name, direction, media type and channel. Incomplete or ambiguous identities cannot silently substitute another endpoint.
- A missing position stays in the document. **Resolve position** lets you review and confirm a layout-only remap or forget that position. Save checks the committed base and protects all route references. No saved file grants permission to patch. External disconnection remains deferred under R02. Future managed Delete must use the existing workflow and remove both intent and live link.
- Explicit session choice avoids accidentally applying a layout to a different graph. **New** reserves an empty revision 0. Layout and bookmark edits stay in memory until explicit save. The UUID-keyed local camera saves after 400 ms of settled navigation and on clean close. Selection, history, patching and Stereo are transient.
- The local editor holds an advisory lock. Saves use a private same-directory file, file sync, previous-revision hard link, atomic rename and directory sync. **Inspect previous** offers recovery by importing under another name. No backup activates automatically. See [paths and commands](../walkthroughs.md#save-a-layout-and-named-views).

## Regression results

Formatting, strict Clippy in three configurations, 10 default tests and 31 all-feature tests passed. M0 inventory, M1 graphical inventory, navigation, all eight temporary patch suites and M2 A passed. All 87 port hit targets were distinct. Maximum zoom anchor error was 0.000130 points. Across 25 topology changes the largest position error was 0.0000071. The three-link deletion batch completed with 59.38 ms post-submit wait. M0's silent-server timeout was 4011 ms.

Ryzen 9 7900X, Rust 1.98.1, PipeWire 1.6.12, headless Sway, software GL. Release interaction runs at 3840×2160 measured injection through paint before swap, without an open session panel. Both met the 100 ms p95 and 500 ms maximum gates.

| Nodes / ports / links | Seconds | Events | p50 ms | p95 ms | Max ms | Idle frames / 5 s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 22 / 87 / 16 | 30.47 | 1140 | 25.76 | 32.10 | 38.58 | 0 |
| 110 / 435 / 80 synthetic | 30.45 | 1000 | 29.87 | 33.45 | 41.64 | 0 |

Measurements and earlier regressions were collected during Slice B. After the reconnect and initial Fit refinements, formatting, Clippy, unit tests, graphical inventory, interaction checks, session recovery and the release build were repeated.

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
python -Bu tests/m2/canvas.py
python -Bu tests/m2/sessions.py
cargo build --locked --release --features gui-qa
python -Bu tests/m1/interactions.py check
python -Bu tests/m1/interactions.py baseline
python -Bu tests/m1/interactions.py dense
cargo build --locked --release --features gui
```

**Limitations.** Owner Hyprland and physical device coverage remain unverified. Real application stream names can change and some hardware lacks usable identifiers. Fault injection simulates storage failures without filling a disk or cutting power. Local storage assumes hard links and directory sync. File validation and writes run synchronously in the UI. Slow storage and maximum-size interactive previews were not benchmarked. Import/export was driven via CLI. The GUI file controls and remap dialog still need owner usability review.

**Changes.** `eec59f5d` records Slice A approval and the deletion contract. `599aa97c` adds the session model, storage, matcher, preview, observation metadata, CLI, canvas integration and schema fixture. `27c60312` extends the M0 server and adds the isolated session driver. No dependency changes. Stop for owner review before Slice C.
