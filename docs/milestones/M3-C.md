# M3 Slice C · Durable rack management

**Approved · [C1 accepted](../reports/M3-C1.md) · [C2 accepted](../reports/M3-C2.md) · [C3 accepted](../reports/M3-C3.md) · [C4 management accepted](../reports/M3-C4.md) · Stop before D**

The owner accepts the Slice B architecture for continued development. Retain one independently supervised native filter worker per active rack. **Final live audio correctness remains outstanding.** The original [M3 contracts, C thresholds and stop rules](M3.md#delivery-and-acceptance) remain in force. This plan changes sequencing and what can be signed off independently.

## Approved scope

C1–C4 form a headless management slice, with an evidence checkpoint after each increment. Permit real workers and rack links only inside verified private fixtures, initially with safety silence enforced. Reserve non-silent rack tests for a separate, explicitly selected diagnostic run on that fixture. Keep normal rack activation unavailable pending live review. Preserve existing M2 operation for sessions without racks. No GUI work, unattended activation, production experiments or further workaround search.

| Evidence | Can be accepted independently | Cannot establish |
| --- | --- | --- |
| C1–C2, offline and process tests | Valid durable documents, safe edits, deterministic planning, IPC and failure reporting | Native registration, links or samples |
| C3–C4, real private PipeWire with muted racks | Supervision, verified identity, observed routing convergence, pauses, cleanup and recovery | Freshness, phase, latency or non-silent continuity |
| Separate signal runs | Individual measured outcomes, including failures | Final live acceptance without the evidence and review below |

A one-quantum-old block of silence is indistinguishable from current silence. Neither a healthy callback counter nor a confirmed link proves sample age. Keep management and signal verdicts separate even when recorded in one run.

## C1 · Documents and deterministic planning — R03, R12, R13

- Extend the existing session with a versioned rack collection, ordered immutable port keys, explicit wet and dry maps, stable processor and parameter identities, committed targets and typed rack references. Reuse the A compiler and limits. Bound aggregate workers, ports, plan memory and serialized size before publication. Document and test each limit and one over it.
- Read v1 unchanged as zero racks. Preview an explicit atomic upgrade to v2 with a recoverable v1 backup. Preserve M2-only writes without forced migration. Namespace imported identities under a fresh inactive session. Reject dangling references, duplicate keys, invalid mappings, unknown schemas and oversized documents. Never persist runtime IDs, launch credentials, transient values or meters.
- Preview desired boundaries, stopped-rack shape diffs, linked dependencies, feedback including dry paths, external link loss, missing or ambiguous endpoints and retained pauses. Distinguish planned rack ports from observed ports. New racks are muted and unrouted. Require explicit resolution of affected references before shape changes. Block removal while referenced or linked.

**Check.** Round-trip v1 and v2 through validation, upgrade where requested, export, duplicate import and ten save/reload cycles. Compare routes, pauses, labels, layout, bookmarks, mappings and keys. Include mono, stereo, asymmetric and repeated channel labels. No writes, backup rotation, revision changes, workers or link operations on preview or unchanged save. Inject failed writes and interrupted upgrade. Recover a complete previous or new document, freeze uncertain publication and report it. No server required for these tests.

## C2 · Manager, IPC and CLI — R02, R03, R08, R12

Extend the [M2 service](../service.md#command-and-ipc-reference) as sole writer. Exercise its normal IPC with a deterministic worker test double before spawning native filters. Provide human and JSON inspection, preview, create, edit, stop, restart, guarded removal and explicit recovery. Preserve edit authority, request expectations, result lookup and bounded snapshots. Reject incompatible clients safely. An older writer must never strip racks.

Show committed revision and target, transient adjustment, worker generation, applied sequence and ramp state, binding, observed route, inhibition reason and next permitted action independently. An accepted request can still be pending or failed. Never label a muted test worker as having applied an audible target.

1. Validate access, revision, compiler limits, feedback and attachable snapshot size before writing. Preserve the four MiB IPC ceiling. Keep adjustments bounded and cancellable. Only explicit commit changes durable values.
2. Persist before dispatching a committed change. On save failure preserve prior committed application and live links. On uncertain storage freeze edits. After durable success with lost acknowledgement or failed apply, retain the new target, show the last proven application or unknown, silence unsafe output and require review. Never blindly replay a command.
3. Preserve M2 pause, forget, rollback and ownership rules. Save removal before releasing the exact owned proxy. Keep in-flight creation durably paused until confirmed. An edit to a route cannot remove the rack. Reject conflicting edits while a reviewed stop or replacement is in flight. Never use telemetry to advance revisions or invalidate previews.

**Check.** Interrupt before publication, after publication before dispatch, during apply and after apply before acknowledgement. Restart and compare disk, worker trace, CLI result and next preview for each. Reject stale, replayed, read-only and oversized requests with zero side effects. Exercise two clients, a 30 s stalled consumer and a forced snapshot gap. Record queue bounds and peaks, require progress and exact convergence within 5 s of healthy reattachment. Verify transient cancel/disconnect produces zero durable writes, safety mute remains available under saturation and layout saves preserve newer rack edits.

## C3 · Real supervision and binding — R01, R08, R12

Use the existing isolated fixture with disposable XDG roots, explicit private socket and verified server PID. Refuse a mismatch before spawning or linking. Keep the diagnostic permission outside the session and ordinary client IPC. Reject ordinary activation of rack sessions with a clear reason before any partial graph change. Keep committed targets intact under the test safety mute.

- Start the manager inactive. After explicit preview and authorisation, spawn one child per requested rack on a private inherited channel. Verify fresh launch identity, server generation, bound node and complete typed port set against synchronized registry observations. Bind by session, rack and port keys. Reject impostors, recycled handles, stale replies and partial declarations. Never fall back to external name matching. Separate verified binding, confirmed links and permission to render.
- On stop, review external disruption, inhibit reconciliation, silence, retire bindings and reap. On crash or stall invalidate the generation immediately, quarantine and reap. Only explicit restart can create a replacement. A late reply from the old worker cannot re-arm it. Monitor control responsiveness and audio progress separately, accounting for actual idle state. Supervise parent death even for a stopped child.
- Treat inactivity as a construction option only. Never use a timer, readiness snapshot or first callback as proof of fresh delivery. Watchdog deadlines detect faults and cannot authorise audio.

**Check.** Verify simultaneous mono, stereo and asymmetric declarations independently. Repeat activation ten times with zero additional children or links. Inject bind collisions, copied properties, reordered and missing ports, delayed old acknowledgements and death during launch. Require zero links to unverified endpoints. Repeat B kill and stall coverage, including callback-only stalls, with detection within 2 s for active stalls and quarantine and reap within 5 s. No false idle stall. Kill the manager with active and stopped children. Within 5 s on a surviving server require zero orphan workers, owned nodes or proxies. Verify unchanged unrelated identities. Run a separate non-silent diagnostic with an independent receiver on the unrelated rack under the B stop rule. Report that signal verdict separately from process cleanup.

## C4 · Reconciliation and recovery — R02, R03, R08, R12, R13

| Observation | Required behaviour |
| --- | --- |
| Proven source loss and unique return | Wait with intent intact. Restore each eligible pair once. Other eligible routes proceed independently. |
| Rack stopped, dead or quarantined | Preserve intent and pauses. Require explicit restart, fresh binding and full preflight. No restart loop or automatic dry path. |
| Unexpected link loss with endpoints present | Persist divergence. Require explicit Resume even after endpoint cycling. Ambiguous ordering requires review. |
| Existing external match or new unsafe feedback | Preserve foreign ownership. A safe match satisfies intent. Silence affected racks and pause unsafe paths without deleting foreign links. |
| Clean manager restart or uncertain history | Always preview and activate explicitly. Preserve M2 unclean-exit review pauses. Resolve uncertain outcomes before retry. |
| Private server replacement | Invalidate old bindings and requests. Preserve M2 server verification for independent routes. Require reviewed rack restart and fresh bindings. A socket path alone cannot prove replacement. |

**Check.** Run five cycles each of source-first and rack-first arrival, changed runtime IDs, worker restart, service restart and private server restart. Count each creation from independent event history. Require exactly one per eligible missing pair within 2 s of both authorisation and complete synchronized availability. Record launch-to-binding time separately. No delay for unrelated missing endpoints. Verify no extra operations after convergence, including repeated activation.

Delete and restart with zero resurrection. Break a different link externally and require zero repairs for at least 30 s, 25 unrelated changes, endpoint cycling and restart until explicit Resume. Verify mixed deletion refusal, failed-save retention, external matches, independent stereo legs, partial rollback and failed compensation, monitor feedback and foreign policy links. Repeat under isolated WirePlumber and report blocked cases. Compare surviving serials, defaults, CLI, disk and independent dumps. No claim of continuity across a dead worker's outage.

## Live acceptance held separately

- Retain [PipeWire #5667](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5667) as an outstanding dependency. No polling or further investigation without explicit owner direction. Preserve the [matched activation evidence and standalone package](../reports/M3-slice-B-internals.md). The captured missed publication explains a sustained delay. [Inactive staging](../reports/M3-slice-B-lifecycle.md) supplies no demonstrated freshness barrier. Retain failed, refused and short captures.
- Keep the [original churn case](../reports/M3-slice-B/churn.jsonl#L1) and [reliability analysis](../reports/M3-slice-B-reliability.md) as a separate open observation. Its 3,584 mismatches do not identify the responsible edge. An upstream resolution of #5667 cannot close it by implication. Retain the termination-boundary silence finding separately too.
- Before requesting live sign-off, demonstrate the failing ordering on the preserved baseline and evaluate a justified candidate on private builds. Repeat the unchanged B suite and independent service-path signal tests from the first delivered sample at 48 kHz / 1,024 and /256. Include cold start, serial and parallel paths, hot output attachment, idle/wake, churn, replacement, explicit recovery, kill and stall. Retain exploratory /128 and /64 where supported. Record actual negotiated latency and compare matched controls. Require zero added algorithmic samples, unexplained quanta, skew, stale or wrong samples, dry leaks and unrelated disruption under the original contracts.
- Preserve every assertion and failure artifact. No startup sleeps, dropped prefixes, shifted comparisons, compensation, dummy receivers, automatic retries to obtain a pass or masking with silence. A failed signal case stays failed. An unrun case stays blocked. Any unrelated audio disruption, unsafe exposure, ownership breach or data loss stops work for review. Preserve evidence of other signal failures and stop the affected live exercise. Independent offline checks can still report their own results.
- Require explicit owner disposition of each outstanding observation. Successful repeats alone cannot close them. Keep ordinary live rack activation, final B live acceptance and M3 exit gated. D retains its own continuity and owner tests and needs separate approval.

## Review package

At each checkpoint record commands, versions, measured counts and timings, failures and remaining gates. At C review run the [existing regression and evidence requirements](M3.md#evidence-and-stop-rules), including M0–M2, A and unchanged B checks, with separate management and signal verdicts. Provide a private CLI walkthrough for migration, preview, activation under safety mute, divergence, explicit restart and cleanup. Stop for owner review. No C result changes the live gate automatically.
