# M2 Slice C · Routing service acceptance report

18 December 2026 · Ready for owner review

[CLI owner walkthrough](../service.md) · [Recorded results](M2-slice-C/results.txt) · [Approved gates](../milestones/M2.md#c--routing-authority) · [UI backlog](../history/ui-review.md)

The headless service restored eligible routes once, preserved external links and kept unexpected disconnections paused through churn and restart. All 18 private service scenarios passed. The evidence for permission changes, peer rejection and late confirmation has the limits described below. All routing tests used isolated servers. No desktop graph, installation, autostart or GUI changes were made.

## Delivery and boundaries

| Local commit | Scope |
| --- | --- |
| `7935e089` | README, charter, milestone status and dedicated UI defect backlog |
| `883aea55` | Cargo manifest and lock, feed, observe, model, session resolve/store and patch mod/native/worker |
| `33e13e2d` | CLI dispatch in main and service mod, IPC, manager and planner |
| `3c5a7819` | Private M0 server controls and M2 service acceptance driver |

The service addresses R01 observation, R02 audio link safeguards, R03 managed intent and R08 independent lifetime. R10 and R12 coverage here is limited to diagnostics, recovery and preview. The service feature uses rustix for Linux credentials and process information. The headless dependency tree excludes egui, eframe and Wayland. No display or GUI heartbeat is required. Screenshots would not exercise this interface. The results include actual CLI output.

**Authority.** A single manager owns the selected document and remote. IPC and disk work run outside PipeWire callbacks. Inspection cannot activate the service. A synchronized snapshot drives planning, with pending work separate from confirmed links. Virtual name and class, application identity and stream, or device identity, profile and role resolve session keys. Port name, channel, direction and media constrain matches. The worker rechecks generation, incarnations, membership, permissions and feedback before dispatch. A collision after binding requires review. A matching external link satisfies intent without transferring ownership.

**Recovery.** A managed edit saves against the committed revision and preserves the layout and bookmarks. In-flight creation is durably paused until observed confirmation. Forget saves removal before releasing the exact owned proxy. Failure to save freezes edits and leaves the live link alone. The running marker makes an unclean exit conservative. On restart all still-enabled routes are paused for review when the previous history is uncertain. Use a clean stop to avoid that additional review. Service-owned proxies are non-lingering. Audio continuity across process or server death is outside this guarantee.

**Reconciliation.** Registry synchronization coalesces related removals. Proven endpoint loss waits for a unique return. An unexpected lost link with endpoints still present persists a pause. A verified replacement server on the same socket can restore active intent after resync. Linux peer PID evidence and disappearance of the old process are required. An uncertain or same-server interruption requires fresh review. Existing pauses survive. Testing found that an unrelated link state transition could stale a worker plan. Automatic reconciliation allows one fresh preflight for an unchanged proposal only when the worker confirmed zero dispatch. Failed or uncertain operations are never blindly replayed.

## Acceptance evidence

Arch Linux, Ryzen 9 7900X, Rust 1.98.1 and PipeWire 1.6.12. The starting private fixture contained 22 nodes, 87 ports, 16 links and one synthetic device. The QA driver ran separate client and manager processes and checked server events, dumps, JSON and stored documents. Timing includes fixture polling. These are control-plane observations, not audio latency or real-time guarantees.

### C1 · Identity and convergence

Ten repeat activations after convergence produced zero extra link operations. Each eligible missing pair was created exactly once. Independent unresolved routes stayed waiting. The 2 s bound starts with synchronized availability and authorization, excluding time waiting for the owner to activate a restarted service.

| Scenario | Runs | Observed ms |
| --- | ---: | ---: |
| Initial creation | 1 | 49.11 |
| Late arrival | 5 | 29.75–33.43 |
| Disappear and return | 5 | 57.07–58.01 |
| Source first and destination first | 5 each | 56.57–58.27 |
| Controlled service restart, after activation | 5 | 48.75–49.75 |
| Reprovisioned private PipeWire server | 5 | 161.89–165.29 |
| Synthetic hardware and application fan-in/out | 1 | 102.83 |

### C2 · Ownership and divergence

A pre-existing external match and a concurrent pw-link winner survived. Extra contributors and destinations stayed intact. A collision quarantined the binding. Combined feedback was blocked while an independent late route recovered. Pause kept the live link. Forget covered missing, external and owned cases. Endpoint cycling did not clear divergence.

| External removal with endpoints present | Observation | Fresh client resync |
| --- | ---: | ---: |
| Plain private server | 30.226 s | 10.73 ms |
| Isolated WirePlumber policy | 30.223 s | 7.19 ms |

Each run issued 45 unrelated changes, required at least 25 observation advances and included a stalled reader. Zero repairs occurred through restart until explicit resume, then one creation. WirePlumber ran its policy profile on a private bus. It removed the original 16 fixture links and changed synthetic application ports **before** management began. The policy run therefore tests Games to Recorder after settlement. Six policy warnings were observed. This does not establish compatibility with every desktop policy or real hardware profile.

### C3 · Interruption and uncertainty

- Termination after staging and before creation produced no link. Interruption after observed creation and before final commit, after durable deletion and before release, and before stereo compensation each produced one addition and one removal. Restart required review and did not resurrect forgotten intent.
- A real second-leg factory rejection rolled back the first link and verified absence. A failed durable removal preserved intent and live ownership and froze writes. A same-server observation break required reactivation.
- Killing the manager removed its link in 18.34 ms on the surviving server, within 5 s. Late confirmation, failed compensation residuals and permission loss were exercised with controlled worker tests. Live kernel or desktop permission revocation was not exercised. GUI presentation of outcomes belongs to D.

### C4 · IPC and recovery

Incompatible versions, oversized frames, stale or replayed commands and second writers were rejected. Peer credentials were read on real sockets. A unit test supplied mismatched UIDs to the same check. No second OS account was used. A controlled responder forced a sequence gap and the client refused continuity. A fresh full snapshot converged in 30.97 ms, within 5 s. After 130 activations the expired request returned unknown, as did results from a prior instance.

Peak observed clients were 2 of 12 and request queue depth 1 of 8. Each watcher has one output slot, with six subscriptions allowed. One stalled subscriber was disconnected in each churn run. Reconciliation continued. The protocol caps frames at 4 MiB, recent results at 128 and outstanding worker operations at one. See the [client contract and exit codes](../service.md#command-and-ipc-reference).

### Release measurements

The headless release run reached live preview in 9.77 ms and confirmed activation in 45.57 ms. Forty fresh status invocations took 8.305 ms median, 8.46 ms p95 and 8.59 ms maximum. Resident memory was 6,968 kB. Over 5 s idle the process consumed zero measurable CPU ticks at the resolution of /proc. This short sample cannot predict sustained load.

## Reproduction and regressions

The service scenarios were run in groups against private fixtures using a copy of the debug service-qa binary. The default invocation below runs the same cases sequentially. Use a regular user runtime directory with PipeWire utilities, WirePlumber, a private D-Bus launcher and the M0 fixture build dependencies. Keep Python assertions enabled.

```sh
cargo fmt --check
cargo clippy --locked --no-default-features --all-targets -- -D warnings
cargo clippy --locked --features gui --all-targets -- -D warnings
cargo clippy --locked --features service --all-targets -- -D warnings
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked
cargo test --locked --features service
cargo test --locked --all-features
cargo tree --locked --features service -e normal
cargo build --locked --features service-qa
SHOAL_SERVICE_CLI=target/debug/shoal python -Bu tests/m2/service.py
cargo build --locked --release --features service
SHOAL_SERVICE_CLI=target/release/shoal python -Bu tests/m2/service.py measure
```

Formatting and lint passed. Rust suites passed 10, 30 and 32 tests respectively. The existing regressions below passed during the slice. Rust and service tests were repeated after the final shared feedback predicate extraction. The earlier GUI runs used isolated headless Sway at scale 1 with software rendering.

```sh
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
```

M0 inventory, churn, audit and loss checks passed. M1 passed inventory, all eight patch cases and interactions including 87 distinct port hits. At 3840×2160 the concurrent 30 s baseline and dense runs measured p50/p95/max of 24.80/26.89/29.94 ms over 1,200 samples and 29.58/34.06/36.25 ms over 1,000 samples respectively. Both had zero idle frames in 5 s. M2 canvas, session and document suites passed, including 21 restored positions with 17 changed IDs and unchanged temporary ownership across document operations.

## Review boundary

Please evaluate the preview, divergence diagnostics and guarded forget workflow on the [private fixture](../service.md). Slice D remains unstarted pending owner acceptance. Managed GUI attachment, unattended startup, safe external disconnection and the separate UI backlog remain deferred.
