# M2 Slice B · Session workflow refinement

**18 December 2026 · Ready for final owner review.** The owner provisionally accepted [layout persistence](M2-slice-B.md). This update changes the GUI and the handling of unchanged saves. It keeps schema 1, the identity rules, camera storage, routing permissions and temporary link lifetime. No service or managed routing work has begun.

[Captured test results](M2-slice-B-refinement/results.txt) · [Controls and shortcuts](../walkthroughs.md#save-a-layout-and-named-views)

## Owner review on the private fixture

Run `./scripts/start-fixture` in terminal 1. In terminal 2 at the repository root, copy the printed socket export and run the following commands. These use disposable data and state directories for Shoal.

```sh
cargo build --locked --release --features gui
review=$(mktemp -d)
export XDG_DATA_HOME="$review/data" XDG_STATE_HOME="$review/state"
realpath tests/m2/sessions/v1.json
target/release/shoal --remote "$SHOAL_TEST_SOCKET" --gui
```

1. Press **Ctrl+I**. Browse or paste the absolute path printed above. Check the proposed name, edit it to `studio`, review the four route statuses and press **Import and open**. Expect the canvas to regain control with 16 links, **Saved** and read-only mode.
2. Click **studio** in the footer. Save and discard should be unavailable. Drag a node, undo, redo and press **Ctrl+S**. Check **Diagnostics** to see the saved revision. Press Ctrl+S again and verify the number stays fixed.
3. Open **Views** from the footer. Pan on uncovered canvas, add a view, save it and recall another. Try rename, replace and delete. Use **Discard layout changes** to restore the saved views and positions.
4. Move a node without saving. Press **Ctrl+E** and export a copy to a new filename. The export should exclude the move. Try the same path again, then cancel. Watch the toolbar and dialog position during file selection, validation and cancellation.
5. On this private socket only, enable temporary patching. Connect Games monitor FL to Recorder playback FL. Check **Saved**, then move a node and discard. The cable should remain in place. Opening a different session resets patch permission to read-only and retains the temporary link until disconnect or exit.
6. Try **Ctrl+N**, **Ctrl+O** and **Recovery**. Recovery opens a new copy after preview. Close Shoal and stop the fixture. The review files remain in `$review`. Use this same terminal to relaunch against them.

## Visual evidence

[Saved controls](M2-slice-B-refinement/saved.png) · [Unsaved edits with a temporary link](M2-slice-B-refinement/dirty.png) · [Open list](M2-slice-B-refinement/switch.png) · [Recovery](M2-slice-B-refinement/recovery.png)

![Named views alongside the live canvas](M2-slice-B-refinement/views.png)

[File chooser](M2-slice-B-refinement/chooser.png) · [Export with unsaved edits](M2-slice-B-refinement/export.png)

![Import and open with suggested name and read-only preview](M2-slice-B-refinement/import.png)

## Findings and acceptance

| Requirement | Result |
| --- | --- |
| Saved state | The former edit flag stayed set after undo. The new comparison checks saved positions and bookmarks, accounting for automatic placement of arrivals. A move, undo and redo produced Unsaved → Saved → Unsaved. Adding, renaming and deleting a new view returned to Saved. The clean save and discard buttons were disabled. |
| No-op saves | After each of ten save/reopen cycles an unchanged commit was required to skip every publication stage. The GUI also checked file names, inodes, timestamps and bytes before and after Ctrl+S on a clean layout with a backup. The stale-base test rejected an unchanged draft after external replacement. |
| Routing independence | The reported dirty transition did not reproduce on cable creation. The old footer also exposed the changing PipeWire observation revision. Both revision counters now live in Diagnostics. The new test starts with 16 external links, creates one temporary cable, and verifies Saved, the same owned link and all 22 positions after editing and discarding. A first discard test exposed an auto-placed MIDI node moving. Discard now preserves live-only placement and patch permission. |
| File handling | GUI tests exercised file selection, path entry, invalid schema, invalid name, suggested `mix_desk` from `mix desk.json`, editable destination, Escape before import, fresh UUID, preview, import and immediate dismissal. Export rejected an existing file, left its bytes intact and copied the exact saved document while the draft was dirty. Open and Recovery preserved temporary ownership. The audit observed no additional routing submissions. |
| Canvas and dialogs | Sessions, Views and Diagnostics are movable non-modal panels. Panning with Views open passed. Exclusive workflows use a stable frame and one Wayland surface. The earlier code hid the toolbar and inspector whenever the session dialog opened and could collapse the body on the cancel frame. These transitions were removed. The GUI test checks the same Cancel position across browsing, preview and export. Cancel, discard and save on window close passed. |
| Persistence | The restart suite restored 21 identifiable positions with 16 numeric IDs changed and repeated the check on same-window Retry. The weak MIDI utility remains excluded from durable matching. Three views, scale 1→2→1, late arrival, invalid camera fallback, equal dry runs, route preservation and injected storage errors passed. |

**Limitations.** The flash reported on Hyprland could not be confirmed directly on the owner's display. Stable geometry and headless screenshots check the application changes. They cannot rule out a compositor-specific flash. The file chooser is implemented inside egui and uses local UTF-8 paths. Directory reads, validation and saves remain synchronous. Large or slow mounted directories were not benchmarked. No new dependencies were added.

## Regressions and measurements

Formatting, strict Clippy in three configurations, default tests (10), all-feature tests (31), M0 inventory, M1 graphical inventory and interactions, eight temporary patch modes, M2 A, the original B restart suite and the new GUI document suite passed, with fixture retries below. All 87 port targets remained distinct. Maximum pointer anchor error was 0.000130 logical points. The three-link deletion batch took 64.61 ms after submission.

Release input injection through paint, before swap, at 3840×2160 in headless Sway with software GL on a Ryzen 9 7900X. The panels were closed during timing. Other isolated tests ran concurrently. Both graphs passed the 100 ms p95 and 500 ms maximum thresholds.

| Graph | Seconds | Events | p50 ms | p95 ms | Max ms | Idle frames / 5 s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 22 nodes, 87 ports, 16 links | 30.35 | 1080 | 27.56 | 32.18 | 40.15 | 0 |
| 110 nodes, 435 ports, 80 links | 30.58 | 920 | 31.68 | 40.32 | 67.48 | 0 |

During churn the independent pw-dump monitor reported “no global 147” during inventory and “no global 144” during link lifetime testing. The strict checks rejected both intervals. Fresh fixtures passed with the same checks. An earlier private restart also reported “Host is down” during provisioning. No errors were allowlisted. Timing and regression runs span the refinement. The final edits to panel input handling and preview expiry were followed by repeated formatting, Clippy, Rust tests, release interaction checks, M2 A and both B suites.

### Reproduction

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
python -Bu tests/m2/documents.py
cargo build --locked --release --features gui-qa
python -Bu tests/m1/interactions.py check
python -Bu tests/m1/interactions.py baseline
python -Bu tests/m1/interactions.py dense
cargo build --locked --release --features gui
```

**Changes.** `a6e028f9` updates the session editor, in-window file workflows, canvas input handling, storage guard and QA instrumentation. `6196f79f` adds the GUI document suite and updates the restart driver. All automated graph mutations used isolated fixtures. Stop for final Slice B acceptance before C.
