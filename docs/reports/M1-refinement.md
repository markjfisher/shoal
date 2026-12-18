# M1 · Direct patching and optional stereo

18 December 2026 · [Updated specification](../milestones/M1.md#slice-3--safe-temporary-audio-links) · [Scored run](M1-refinement/results.txt) · [Original Slice 3 evidence](M1-slice-3.md)

**M1 formally accepted on 18 December 2026.** Owner testing on Hyprland confirmed navigation, zoom, highlighting, search, layout undo/redo, direct patching, optional stereo, independent channel removal and invalid-target feedback. Preserve the second preview cable only over compatible targets and single-cable cross-channel drops.

The owner approved the original Slice 3 functionality on the private fixture. This report covers the subsequent interaction changes. All routing tests used disposable PipeWire servers. The production graph was untouched. M2 implementation remains gated on specification review.

[![Three application outputs feeding the same Music input, with the other routes preserved](M1-refinement/mix.png)](M1-refinement/mix.png)

## Owner review

Run `./scripts/start-fixture` in terminal 1. In terminal 2 copy the printed export and GUI command. Verify **shoal-m0**, the full private socket path and the 16-link baseline. Click **Read only** and enable patching for this connection. Keep any desktop window read-only.

1. **Single port.** Drag Games sink monitor_FL to Recorder sink playback_FL. Release should create one link. Repeat the drop and check that the count stays at 17. Select the wire and click **Disconnect this link**.
2. **Stereo.** Turn on the toolbar checkbox. Repeat the drag. Look for both preview cables before releasing. Inspect the two solid wires. Remove one and verify the other survives, then remove it. A separate **Disconnect FL + FR** action is available for an eligible owned pair.
3. **Individual channels.** With Stereo still on, try an AUX output or FL to FR. Only the chosen ports should connect. Try dropping on the background, then hovering over an output or a return to the same node. Check that rejection is clear before release and no command is sent.
4. **Everyday routing.** With Stereo off, add App0 and App2 monitor_FL to Music sink playback_FL. The original App1 link and each application's other destinations should survive. Check the new links individually, then remove them. Closing the window also releases temporary links.
5. **Optional failure test.** Close the normal window first. Keep the private server running. Use the test build below and enable Stereo before connecting Games to Recorder. It intentionally asks the private server for an invalid second input. Open the footer details to check the rollback. Restart the normal build after this test.

```sh
case "$SHOAL_TEST_SOCKET" in
  /tmp/shoal-*/shoal-m0)
    SHOAL_TEST_REJECT_RIGHT=1 cargo run --locked --features gui-qa -- --remote "$SHOAL_TEST_SOCKET" --gui
    ;;
  *) echo "Copy the socket export from scripts/start-fixture" ;;
esac
```

Check legibility and targeting at both desktop sizes. Close the window and stop the starter with Ctrl+C. Final usability acceptance on Hyprland remains with the owner.

## R02 and R09 · Routing evidence

The private Wayland driver used synthetic pointer input through the regular GUI path. It compared previews with IDs obtained independently from the fixture, checked worker submissions and modal state, and verified actual link identities, serials, endpoints and channel mapping through stable pw-dump intervals and pw-link listings. Server lifecycle auditing and the independent monitor covered routing changes. A valid drop adds a route without replacing any contributor or destination. The tests establish topology. Audio summing was outside this review.

| Operation | Passed | Median ms | Maximum ms |
|---|---:|---:|---:|
| Single creation | 10/10 | 48.935 | 49.70 |
| Single removal | 10/10 | 94.940 | 110.79 |
| Stereo creation | 10/10 | 64.320 | 64.85 |
| Paired removal | 10/10 | 127.855 | 128.11 |

All 40 checks were below 2 s and all 20 cycles returned to the 16 original links. Debug timings cover release to receipt of the painted terminal result for creation. Removal starts before the driver's button lookup and click. Reference queries follow each measurement. The previous run timed a different control sequence, so these are acceptance measurements rather than a speedup claim.

- **Additive routing.** Verified an existing output to an unused input, then occupied outputs to an occupied input. App0 and App2 joined App1 at Music FL. Both prior link identities survived adding the third source. Repeating the same drop did not increment the submitted count or change the server. External recreation reused ID 142 with serial 416 replacing 396. Shoal dropped ownership.
- **Picking and previews.** The driver checked preview endpoints, rings and the actual submitted result. Wrong-direction and feedback targets had a red cross and a reason before release. Read-only dragging, invalid drops, Escape, empty canvas and a revision change during drag produced zero submissions. Overlapping curves still offer an explicit choice.
- **Stereo.** Single-port mode is the default. Matching audio FL and FR must be unique on the selected sides. Missing, ambiguous, crossed and AUX mappings fall back to one port. Offline tests also reject a mapped companion lacking permission. No positional inference or coupling is stored. The live test removed FL alone with Stereo enabled, verified FR remained and removed FR separately. An exact duplicate is a no-op even if its counterpart is missing. Drag the missing channel to complete the pair.

## R03, R10 and R12 · Failures and lifetime

- **Real second-leg rejection.** The private link factory rejected input 4294967294. Shoal released newly created left #142 and verified absence. When left #143 already existed, a drag on the missing right preserved #143 and its serial. Neither case created a residual right link. The footer opens details on demand.
- **Server loss.** A stopped server left one dashed proposal and 16 confirmed links. A second gesture was refused as busy without another submission. Killing the server marked the result unknown, cleared ownership and disabled patching.
- **Slow UI.** During two 2 s pauses the controller issued 105 changes per trial. On resumption the worker had advanced 54 and 55 revisions respectively. The first painted views showed live and disconnected state respectively, with one result each. Acknowledgement is automatic after copying the result. The last eight failed or unknown outcomes remain accessible for this connection until cleared.
- **Lifetime.** Both temporary links disappeared in 157.539 ms on normal close, 70.432 ms on SIGKILL and 78.792 ms on client severance. The original links, metadata and configuration survived. Reopening started read-only without replay. The 5 s gate passed in each trial.
- **Offline faults.** Tests cover stale identity and ID reuse, wrong media, indirect cycles, permission denial, a missing removal observation during rollback, partial removal, timeout and late paused confirmation without resubmission. These fault cases are deterministic simulations. The connection loss and second-leg rejection above used the real private daemon.

## Interaction sequence

All screenshots are actual grim captures on headless Sway with native Wayland, scale 1 and software rendering. Times are relative to each process. All are generation 1. Default size is 1920×1080.

| Scenario and seconds | Revision | Expected and observed |
|---|---:|---|
| Cycles 4.541 → 4.893 → 5.200 | 34 → 38 → 38 | [Stereo preview](M1-refinement/preview.png), [solid pair](M1-refinement/created.png) and [wire inspector](M1-refinement/inspect.png). 16 links become 18. |
| Cycles 9.308 → 9.808 | 95 → 99 | [Additional input](M1-refinement/contributors.png) then [three contributors](M1-refinement/mix.png) without a prompt. |
| Guards 1.221, 1.512, 2.020 | 2, 2, 3 | [Wrong direction](M1-refinement/direction.png), [feedback](M1-refinement/feedback.png) and [stale release](M1-refinement/stale.png). Baseline intact. |
| Guards 2.865 → 4.011 → 4.563 → 5.449 | 3 → 7 → 8 → 9 | [2560×1440 stereo preview](M1-refinement/desktop.png), [4K pair](M1-refinement/large.png), [FR alone after removing FL](M1-refinement/individual.png), [single AUX preview](M1-refinement/aux.png). |
| Loss 1.045 → 1.499 | 2 → 3 | [Pending cable](M1-refinement/pending.png) and [unknown outcome](M1-refinement/unknown.png). |
| Failure 1.451, 2.004 | 5, 8 | [Requested diagnostics after rollback](M1-refinement/failed.png) and [non-modal failure with pre-existing left](M1-refinement/failure-notice.png). |
| Separate trials 1.298, 1.260 | 9, 6 | [Ambiguous selection](M1-refinement/choice.png) and [close with two owned links](M1-refinement/close.png). |

## Regression and scope

The scored run passed formatting, strict Clippy, 10 default and 21 all-feature Rust tests, the locked CLI build and both GUI builds. The M0 suite passed ten snapshots, 25 changes, auditing and negative tests. Slice 1 passed ten cold starts (maximum 231.040 ms), 25 live changes (maximum 42.306 ms), health checks, backpressure and three explicit retries. The monitor reported 52 and 178 known optional SPA parameter diagnostics respectively. No monitor retry was needed in the scored run. Slice 2 passed 87/87 port hits, search and tracing, ten zoom/pan cycles and layout checks over 25 updates.

| 4K release replay | Samples | p50 ms | p95 ms | Max ms | Idle paints |
|---|---:|---:|---:|---:|---:|
| [22 nodes, 87 ports, 16 links](M1-refinement/baseline.json) | 1224 | 24.531 | 26.173 | 28.746 | 0 |
| [110 nodes, 435 ports, 80 links](M1-refinement/dense.json) | 1080 | 27.705 | 29.529 | 33.431 | 0 |

These are 30 s release replays at 3840×2160 using the [Slice 2 method](M1-slice-2.md#release-frame-latency) on the Ryzen 9 7900X. The dense scene is an in-memory five-copy projection. Results include telemetry through the end-of-paint callback. They exclude physical input and display scanout. Gates are p95 ≤100 ms and maximum ≤500 ms.

### Changes and decisions

- `03154b8d` updates src/patch/{mod,worker,tests}.rs and src/gui/{canvas,mod,navigation,patchbay}.rs. Hover and release share the same gesture resolver. The worker still checks generation, revision, binding identity, media, permissions, feedback and relevant link membership. The additional contributor consent requirement was removed. Confirmed topology still comes solely from the observer. The native proxy and ownership implementation is unchanged.
- `42edafc5` updates src/gui/qa.rs and [tests/m1/patch.py](../../tests/m1/patch.py) for preview and command counts, terminal results, direct operations, non-modal refusals and the revised fan-in semantics. The reporting change updates PROJECT.md, README.md, the M1 specification and the historical report link. No dependency changes.
- An early test caught an ambiguous wrong-direction error message. A screenshot also showed that a busy notice could mask a later unknown outcome. The revised footer prioritizes the terminal outcome. Failure details open only when requested. The enablement prompt, ambiguous cable picker and close-with-links prompt remain deliberate safeguards.
- A concurrent revision can still invalidate a drag. Stereo remains two sequential PipeWire operations with compensation. The UI retains only the current connection's recent diagnostics. The actual desktop graph, GPU presentation and owner usability of this revision remain untested here. No persistence or M2 work was undertaken.

### Reproduce

Use the [original prerequisites](M1-slice-3.md#commands). Run sequentially from the repository root. GUI builds share executable paths. The harness creates its own verified private servers and native Wayland displays. Captures go to target/m1-refinement.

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
