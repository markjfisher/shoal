# M3 D3b · Mixer parameter inspector

20 December 2026 · [Approved checks](../milestones/M3-D3.md#d3b--parameter-inspector-and-service--r0304-r08-r10-r1214) · [Owner walkthrough](../rack-parameters.md) · [Run transcript](M3-D3b/wayland.txt) · [100 individual saves](M3-D3b/commits.csv)

**Ready for owner review of control and persistence.** D3a accepted. Stop before D3c. The real private workers enforce silence. A successful save confirms the durable target. The helper receives no parameter dispatch, reports no applied value or sequence and provides no ramp or level evidence.

## Inspect the changes

| Wayland evidence at 1920×1080 | What to check |
| --- | --- |
| [Local proposal](M3-D3b/draft.png) | Enter leaves −11 dB local. The saved trim remains −6 dB. |
| [Editor](M3-D3b/held.png) and [read-only viewer](M3-D3b/viewer.png) | Both show the same temporary target separately from saved trim. Only the editor offers Save target and Cancel. |
| [Saved trim](M3-D3b/saved.png) | After cancellation, a new −10 dB save updates the plan. Application is unavailable. |
| [Intermediate mix](M3-D3b/stage.png) | A signed coefficient belongs to one specific source of Mix 2. |
| [Dry review](M3-D3b/bypass.png) | The request identifies Aux B and the skipped processing. Saving is disabled until review. |
| [Stale proposal](M3-D3b/conflict.png) | A competing commit invalidates the proposal. The inspector shows the new saved value and requires fresh review. |

## Implementation boundary

- Service `4fac85e8` shares typed validation and publication with C2. GUI `52d47869` uses rack and processor UUIDs and the semantic key, including the source UUID for a send. A fresh preview and the manager's existing expectation, edit permission, private server, binding, storage and feedback checks guard submission. A scalar edit leaves the routing plan and lifecycle alone.
- Keyboard and pointer input coalesce into one local proposal. **Set temporary** explicitly shares a numeric target for up to 30 seconds. An accepted adjustment holds one IPC connection. Its lifetime is bounded by client presence, worker generation, binding and expiry. No per-frame request stream. The editor locks the target until save, cancellation or expiry. Other viewers can inspect it. An authorised competing edit can invalidate a proposal.
- **Save target** publishes one validated scalar through the existing session editor. Input and stage gain and output trim use −90…+24 dB. Signed sends use −1…+1. Saving zero retains the send. Mute and bypass are durable-only proposals. Dry bypass skips input gain, wet processing and output trim. Output mute and enforced silence still win. Changes to maps, sources, sums or stage order are outside D3b.
- Clean, verifiably absent stopped plans allow durable edits. A restart hold, including a deliberate stop carrying that hold, is conservatively read-only until reviewed restart. No automatic recovery. Navigation never grants edit access. The [future studio workflow review](../UI-backlog.md#active-studio-workflow--d3a-acceptance) covers routine operation versus import, restoration and recovery.

## Evidence

Focused tests at `7cf665f8` passed together in the isolated fixture.

- The graphical exercise used a real attached editor and viewer, three private filters and a dirty system layout. Nine saves covered trim, reset, mute, bypass, input and stage gain, a stage send and a matrix send at zero and −1. The driver checked the document, viewer and editor, compared previous versions during the sequence and reopened the saved plans after service restart. Saving the layout preserved the rack edits. Enter, a 20-move slider gesture, cancellation and leaving a proposal caused no implicit save.
- Two CLI clients submitted against the same reviewed revision while a GUI proposal was open. One succeeded and one received stale status 3. The next 100 commits advanced revisions 8–107 in 5.97 s including testing overhead. All 200 window observations and 100 disk comparisons agreed. Worker PIDs, generations, bindings, link identities and routing intentions stayed stable. The independent graph audit reported no changes.
- One batch of 256 adjustments retained its final −15 dB and counted 255 superseded values. A 257th value and a second simultaneous adjustment on one rack were refused. A five-rack fixture held four leases, refused the fifth and stopped cleanly at capacity. Client kill, explicit cancel, expiry and leaving the workspace released temporary state. Session and backup bytes and modification times were unchanged. The service grants a 30 s lease and retires it on polling. Observed client completion was 30.007 s.
- A clean stopped GUI save started no worker. Explicit stop retired the lease. Restart produced a new generation with no adjustment. Commands against the old review and quarantined worker were rejected. An early test compared file bytes across a deliberate restart and failed. Five isolated repeats showed only the revision changed. A control with no adjustment advanced 6→10 during route restoration. The final test checks identical document content apart from revision across that lifecycle operation, with separate exact file checks around transient changes and rejected commands.
- Non-finite, wrong-type, out-of-range, foreign-processor, read-only, missing authority and wrong-instance attempts failed. An external output link and returning sink monitor closed a loop through the dry source. The old review failed as stale. A fresh bypass request failed feedback validation. Both external links and the saved document survived. Existing C4 cases also exercised staged routes, monitor paths, external satisfaction and divergence.
- A directory at the backup path forced a private save error and froze subsequent writes. [C2 fault replay](M3-D3b/model.txt) separately exercised rejection, lost acknowledgement, interrupted publication, explicit recovery, IPC limits and slow-client resync. The interruption before dispatch had the new revision and no dispatch. Interruption before acknowledgement recorded model application but left the caller uncertain. Uncertain publication froze writes with zero dispatch. C3 rejected stale worker acknowledgement. These are service and model tests. The native worker has no parameter acknowledgement to simulate. Unknown GUI replies require verification and are never retried automatically.

## Reproduction and regressions

Use the existing private Wayland test dependencies at the repository root.

```bash
cargo build --locked --features gui-qa,service-qa
scripts/build-muted-worker --qa
export SHOAL_SERVICE_CLI="$PWD/target/debug/shoal"
python -Bu tests/m3/d3b.py
python -Bu tests/m3/c2.py
python -Bu tests/m3/d3a.py
python -Bu tests/m3/d2.py
```

- Format, Black and Clippy with warnings denied passed. Rust tests passed in overlapping builds without defaults (24), with service (51), GUI (54) and all features (54). All 14 offline A release tests passed.
- M0 inventory, M1 display, interactions and temporary patching, M2 canvas, sessions, documents, service and managed GUI passed. The release interaction suite hit 87 distinct ports. Baseline 1,080 samples measured 27.81/31.64/60.81 ms p50/p95/max, dense 920 measured 31.93/39.46/52.62 ms. Both measured zero idle frames in five seconds. These measure the existing graph gestures.
- C1 private, C2, C3 muted, C4 and D1 passed. The private WirePlumber variant still reports **blocked App0 monitor** waiting for monitor_FL. D2 passed across split runs. One concurrent shapes run timed out waiting for 90 ports after creation. Only two rack pins were visible in the test output. The unchanged case passed separately. The initial miss remains unexplained. D3a creation, edge cases, scale and navigation passed. The release starter opened, reopened and imported the studio sample. Regressions ran during development with separate QA binary copies. D2, D3a and the focused tests used the final GUI and service build.
- [Earlier regression commands](M3-D1.md#reproduction-and-regressions) and [private policy variants](M3-D2.md#tests-and-limitations). No production graph experiments, M2 non-silent replay, B live tests, C3 signal mode or upstream polling. Live continuity remains failed. The original transient churn anomaly, activation failure tracked under PipeWire #5667, termination-boundary observation and unexplained clock discontinuity followed by latched silence remain open. All live signal assertions stand.
