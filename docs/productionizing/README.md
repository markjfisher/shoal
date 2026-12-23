# M8 · Transition to an installed owner studio

**Approved plan f2d6015f · 22 December 2026 · R01–R10, R12–R13.** See the [private qualification report](../reports/installed.md) and [desktop handover](owner.md). The owner has since installed, migrated and adopted Shoal. See the [current roadmap](../roadmap.md). The original acceptance contract follows.

The test of success is simple. From any directory, start the saved studio once, hear the intended audio, edit it while running, close every window and reopen it with the same processing and routes. Stop cleanly and return to Carla without reconstructing the graph by hand.

Use [the existing requirements](../../PROJECT.md#3-product-requirements), the owner's notes in this directory (`startup.md`, `configuration.md`, `ui-backlog.md`) and the [prioritised backlog](../history/ui-review.md). Build on [the last candidate](../reports/owner-daily.md) and [desktop evidence](../reports/owner-transition-baseline.md). The historical [preview runbook](../owner-preview.md) applies only to the archived build.

## Delivery order

One integrated candidate and qualification report, with focused commits and **one review before any desktop trial**. These are work sequences inside the delivery. Stop early for a material defect, failed safety or signal gate, or a decision that changes scope.

1. **Make the studio portable.** Install the service, GUI and helpers into a disposable user prefix. Resolve settings and document locations once. Rehearse migration and restoration before relying on the converted environment.
2. **Unify startup and live editing.** Bring desktop verification, automatic activation, worker supervision, editing and recovery into the normal service. Exercise the installed executable on a verified hardware-free server. Remove the personal build and operational path after equivalent tests cover the shared path.
3. **Finish everyday interaction.** Deliver routing scope, independent inspection, saved views, session operations, actionable status and recovery. Requalify the complete installed workflow. Supply a versioned local kit, exact install, migration and rollback commands, measurements, screenshots, checksums and residual risks together.
4. **After separate authorisation**, install and rehearse on the desktop, then verify rollback. Decide on extended owner use from that evidence. Schedule the consolidated UI refinement alongside evaluation. Cosmetic work does not gate the first trial.

## 1. Installed behaviour and storage

Proposed commands, **not available in the current build**.

| Command | Contract |
| --- | --- |
| `shoal start` | Start the configured studio in the background. Wait for a bounded readiness result. A repeat for the same configuration and session returns existing status. A different session requires an explicit switch. |
| `shoal start --session gaming.json` or `shoal start --config /absolute/path/config.toml` | Override this invocation only. Show the resolved paths and UUID in diagnostics. A combined invocation gives the explicit session precedence. |
| `shoal` or `shoal gui` | Attach to the running instance, including an override session. If absent, offer Start, choose a session or work offline. Opening a window alone cannot activate audio. |
| `shoal status [--json]` | Report the actual instance, session, readiness, rate, quantum, workers, applied changes, waiting or paused routes, faults and next actions. Preserve watch, explain, validation, dry run and result diagnostics. |
| `shoal stop`, `shoal restart` | Target the verified running instance even if the config file changed. Stop reconciliation, inhibit workers, release only owned links, reap and verify. Restart the same studio unless explicitly changed. No overlapping instances. |
| `shoal emergency-stop` | Independent of the GUI and responsive service IPC. Verify user, process incarnation and executable before signalling. Persist a recovery hold, verify descendant and link cleanup and report uncertainty. No automatic relaunch. |

Use the existing manager, local same-user IPC, per-remote exclusion and document locks. Keep revision and generation expectations inside routine clients. Use one foreground service entry point for direct launch and the optional systemd user unit. Coordinate ownership so a direct launch cannot race or replace a supervised instance. Ship a disabled unit with graceful stop and no restart loop. Test it in an isolated user environment. Enabling login startup is a later explicit choice.

Install from a locked Arch source build into a user-selected prefix, initially `~/.local`. Provide a versioned payload, one `bin/shoal` entry and a matching sibling helper set resolved from the installation. Pin one version for a running instance. Include upgrade, previous-version selection and manifest-based uninstall that keeps user data. No checkout, Cargo, personal profile, shell exports or QA flags required at runtime.

### XDG contract

| Root under the user's XDG directories | Contents |
| --- | --- |
| `$XDG_CONFIG_HOME/shoal` (normally `~/.config/shoal`) | `config.toml`, existing `ladspa-folders.json` and `lv2-folders.json`. Local plugin trust stays independent of every document. |
| `$XDG_DATA_HOME/shoal` (`~/.local/share/shoal`) | `sessions/*.json`, existing reusable `racks/`, presets and durable processor assets. Keep transaction-critical previous revisions and recovery records with the store. |
| `$XDG_STATE_HOME/shoal` (`~/.local/state/shoal`) | UUID-keyed local camera, bounded diagnostic logs, migration manifests and recoverable backup sets. |
| `$XDG_CACHE_HOME/shoal` (`~/.cache/shoal`) | Rebuildable discovery caches. Deleting these must never remove trust or processor state. |
| `$XDG_RUNTIME_DIR/shoal` | Private sockets and runtime coordination. Refuse unsafe or unavailable runtime directories. Durable recovery must survive logout. |

Keep the [current session and library roots](../../src/session/store.rs) because both already contain owner data. This is the one material variation from the illustrative directory tree. Avoid moving the entire library or maintaining two searchable copies. Use the same resolver for GUI, service, helpers and CLI.

```toml
[session]
default = "studio.json"

[service]
restore_routes = true

[logging]
level = "info"
```

Bare session names with or without `.json` resolve in the session store. Permit absolute document paths. Resolve relative paths containing directories in TOML against that file's parent, including the owner's `sessions/default.json` example. Require absolute explicit paths on the CLI when supplying a directory. Configuration overrides do not relocate trust stores. Diagnose missing, invalid or conflicting configuration before mutation. Never silently open an empty replacement. Setting `restore_routes = false` leaves saved routing dormant and dependent outputs inhibited until explicitly enabled. Changing defaults affects the next start only.

### Migration and reversal

1. With writers stopped, inventory and hash the **working** `target/owner/voice/local/data/shoal/sessions/studio.json`, previous revision, holds, UUID camera and associated assets. Record existing destination sessions, library, trust lists and configuration. Protect a dated backup outside the checkout **before cleaning or rebuilding**. Keep sensitive data local.
2. Offer dry run first. The reviewed source is schema 3, revision **348**, five racks, five LADSPA processors, 41 intentions including both enabled Chromium channels, 24 node records, 23 positions and two bookmarks. Verify actual content against the manifest at execution. Stop on drift or a name/UUID collision. The release template lacks later edits.
3. Copy the validated document byte-for-byte to the selected store. Preserve every UUID, route key, endpoint, pause, channel map, gain, plugin identity/state, graph, label and view. Carry over verified recovery state and camera. Exclude stale locks, caches, deployment-specific handover settings and old render authority. Merge trusted roots only with explicit local approval. Check the custom RNNoise directory and actual amp, RNNoise, ZamComp and LoudMax binaries independently of imported paths.
4. Stage writes privately, validate and sync before publication. Publish the default config last. Journal multi-file progress so interrupted migration can resume or restore originals. Repeating an identical migration is a no-op. Never overwrite a differing destination or reset a hold. Preserve the untouched preview and a pre-upgrade copy for older readers.
5. Test restore into empty XDG roots and compare semantic identity, render output, links offered by dry run, layout and camera. Exercise corrupt input, interrupted writes, concurrent writers, permission failure and low space. Back up configuration, durable data and state together. Reverting software must preserve new work separately and restore a compatible snapshot before opening with older binaries.

## 2. One live service

Replace the `owner-preview` build chain, embedded template, owner command allowlist, fixed edges and `--voice` launcher with one production service. Preserve historical sources by revision and retain isolated diagnostic builds and fixtures. Give native processing a normal runtime independent of private test grants. Diagnostics must still refuse hardware and wrong servers. No GUI action, import or service reconnect may turn a diagnostic fixture into a live studio.

**Startup.** The explicit start of a configured studio authorises ordinary operation. Internally validate the document, trust, plugins, server identity, profile, channel maps and feedback. Start workers inhibited, verify fresh generations, reconcile eligible links and release each safe path only after its required bindings and applied state are confirmed. No separate stage or arm command. Derive dependencies from the current graph, never a fixed count. Missing optional apps wait without silencing Master. A missing required processor or ambiguous endpoint blocks the affected path with a visible reason. Keep healthy branches available and report degraded readiness honestly.

A newly created rack starts silent in the active studio and becomes usable through ordinary patching. Persist intentional stops separately from transient absence. Test cold start with an absent device, return under a new numeric ID, ambiguous replacement and a deliberately stopped rack. Only the uniquely resolved, enabled path may resume.

**Recovery.** Preserve divergence pauses, deliberate stops and crash holds through restart. Reject stale decisions. On server replacement revoke old authority and bindings. Require explicit recovery after uncertain shutdown, fault or lost authority. A clean endpoint return restores only eligible intent with fresh validation. Keep the GUI attached where possible and show what Resume, Restart rack, Retry or Forget will change. No automatic dry fallback, global graph policing or application allowlists. Preserve [ownership and feedback scope](../milestones/routing-scope.md).

**Editing.** One optional per-window edit toggle protects mutations. Within an active studio, create and open a rack from its name and Mono/Stereo/Custom preset, with advanced channel controls on demand. Provide full supported gain, trim, mute, deliberate bypass, matrix, LADSPA/LV2 insert/remove/reorder, parameter/state/preset, serial/parallel, nested rack and routing operations. No preview-specific caps. Keep validated ranges, finite-output protection, smoothing and explicit review of destructive or consequential changes.

- For compatible edits prepare and validate off the audio thread, persist the validated change transactionally, publish preallocated plans at a block boundary, preserve unchanged histories and reclaim on the control thread. Keep plugin lifecycle, loading and state work off RT under existing thread ownership. Show transient, committed, pending and applied state separately.
- External port declarations remain immutable for a worker generation. Editing ports in the running studio shows affected connections, preserves retained IDs and performs a controlled replacement of that rack only. Confirm removed routes explicitly. Verify new bindings before release. Disclose any required local interruption in advance.
- A rejected preparation leaves the old live plan and document intact. A failure after durable commit exposes the unapplied revision, inhibits any unsafe path and offers explicit recovery or a validated compensating revision. Never report success from persistence alone. Preserve worker isolation and existing real-time and concurrency limits.

## 3. Remembered routing and everyday UI

Keep the existing application selector, per-channel route and one-to-many resolver. Add a small typed scope on the saved playback route. No application-specific rules.

| Gesture | Result |
| --- | --- |
| Remember off | Connect once. Show that the wire expires on stream destruction. Never silently save. |
| Remember on, ordinary default playback | Apply to every matching default stream, including overlaps and future arrivals. Existing documents retain this behaviour. |
| Remember on, declared target | Offer **Also connect when targeting Null Audio** (using the actual resolved destination) or **Connect once**, plus Cancel. Show the extra destination and scope before committing. Persist the default matches plus this chosen target only, never all browser traffic implicitly. |

Use the destination's stable semantic selector. Never persist numeric target 32, a node suffix or a display name alone. Resolve live target evidence against the current generation. Unresolvable or ambiguous targets remain visible with a temporary option. Require reliable node or owning-client identity, class, stream and exact port/channel evidence. Unique peers, hardware and rack matching stay strict. Show the scope and matching/excluded streams in Routes and let the user narrow or remove a rule. Reuse one rule per channel for overlapping scope, with no duplicate links. An external match stays external, including after Forget. Changing an advertised target gives no permission to remove another participant's links.

Re-evaluate on a live target change. Withdraw only the confirmed Shoal-owned addition that no longer qualifies, after rechecking ownership and other matching intent. Preserve external links, pause on uncertain outcomes and distinguish policy withdrawal from external disconnection. Show any expanded scope during import or session switch before authorising restoration.

Keep new metadata in the versioned JSON session. Read schemas 1–5 unchanged. Propose schema 6 when first saving extended scope, with strict validation, prior-version backup and round-trip import/export. Preserve modular graph support when advancing beyond schema 5. Refuse unknown scope or downgrade that would change behaviour. Keep route scope when editing layout or processors.

**Everyday UI is part of the candidate.** Follow [P0 and P1](../history/ui-review.md). Open stopped and live racks, expand nested content, inspect parameters and wires, search, pan, zoom and recall views without enabling editing. Keep Views open across recalls until Escape or Close. State clearly that Save layout stores positions and named views together. Local camera restoration is automatic. Routing and committed processing save immediately. Navigation, transient controls and endpoint churn cannot dirty the layout. Viewing another session or importing one cannot replace running audio. Switching requires an explicit, validated handover with a return path.

## 4. Acceptance and handover

Run the actual installed payload against disposable XDG roots and a verified private replica. Use the existing QA barriers only for injections and identify those runs separately. Reuse unchanged M0–M6 evidence, rerun affected regressions and preserve every failed run. No new exploratory scheduling campaign.

| Acceptance area | Minimum evidence for owner review |
| --- | --- |
| Installation and lifecycle · R03, R08, R12 | From outside the checkout, three clean start/stop cycles including a restart. Race two starts and attach two windows. Exactly one manager per server, one worker per active top-level rack, zero duplicate pairs. Test overrides, missing config, wrong server, disabled restoration, stale IPC, GUI absence, emergency stop and an optional unit rehearsal without login enablement. Verify all owned resources gone after each stop. |
| Persistence · R03, R05, R06, R13 | Complete the migration and failure matrix above. Preserve all original and unrelated data, no silent default changes, no trust from import. Save/reopen, restore a backup, move the kit and uninstall with data intact. Re-run with no checkout or preview environment. |
| Live changes · R04–R09, R12 | Exercise every listed edit class while independent audio runs. Include one mixed LADSPA/LV2 chain, nested copies, port replacement and undo where supported. Verify expected PCM, applied controls and state across restart. Inject stale edits, failed preparation, failed publication and interrupted persistence. No false applied state, unrelated PID or link change, RT allocation or callback-side destruction. |
| Routing · R01–R03 | Run overlapping default and targeted browser streams in both arrival/departure orders. Recreate a Null-targeted player ten times, including numeric ID reuse and changed Null ID. Each eligible active incarnation converges to exactly one Desktop FL/FR pair alongside external Null. Zero unsolicited Chrome links on Discord-targeted playback. Verify external matches, explicit external removal, ambiguous peers, missing IDs, stale refusal, proven retirement in flight, link-only loss, uncertain creation and persisted divergence. Require both channels before stereo success. |
| Audio and recovery · R04, R08, R10, R12 | At 48 kHz / 1,024 repeat the [owner signal and operations matrix](../milestones/owner-preview.md#minimum-private-evidence-before-requesting-hardware) using automatic startup in place of the retired handover commands, with matched native control, all 15 inputs and ten continuous minutes. Include 100 live changes, GUI reconnect and a slow client. Record latency and reported latency separately, p99/max callback time, headroom, CPU, RSS, meters, serials and xruns. Score every eligible sample, no crossfeed, clipping, missing, stale or extra blocks, unexplained errors or deadline misses. Test missing/changed plugin, invalid output, death, callback stall, endpoint loss/return and forced exit. Apply the [four synchronous verdicts](../milestones/D5-synchronous.md), including ≤2 s stall detection and ≤5 s containment and reap. |
| Desktop interaction · R07–R10, R13 | Drive the installed GUI on private Wayland. Verify all P0 actions in view and edit modes, two bookmarks recalled repeatedly without closing, unsaved-change handling, simultaneous clients and visible paused-channel recovery among 39 healthy routes. Retain screenshots and measured audio across window closure. Verify native dialogs and hardware rendering separately on Hyprland. |

**Stop and retain evidence** for unsafe output, wrong routing, loss of control, data loss or failed required signals. Report failed, blocked and unrun cases separately. The earlier inhibited setup exception was conditional on physical precautions and zero render authority. It cannot justify an active glitch or silently extend to unattended startup. Keep [D5](../milestones/M3-D5.md), /256 failures, scheduling and stall history, unexplained churn, clock gaps and upstream dependencies open. No timing compensation, forced driver, discarded startup samples, issue polling or pass by rerun.

### Separately authorised owner evaluation

1. Supply a staged installation and verified backup/restore manifest first. Capture current Carla settings, default devices, mute flags, links and levels. Preserve the original projects, external devices and master gain path. With hardware silenced and consumers closed, the owner stops the competing managers. Verify their exit and retained external links before starting Shoal. Never run both restoration systems together.
2. Use normal start, status and GUI commands. Review actual bindings and quiet output before raising monitoring. Compare matched ordinary windows against Carla at the same rate, quantum, levels and activities. Record ERR deltas separately for setup, active use and shutdown, with timestamps, audible symptoms and stream recreation. Repeat browser overlap, Omaview seek, settings open/close, wet Voice to both virtual microphones, Line, layout recall, live edits and GUI restart.
3. With a consenting remote peer, verify clear two-way Discord speech and the actual return path, including absence of duplicate audible feeds. Check distinct local and remote phrases and overlap on both Recorder Sink channels and through a real Transcribe Source consumer. Air horn and loopback are insufficient. Missing peer or consent leaves that evidence open.
4. On a material fault or at trial end, silence hardware and close clients. Stop Shoal, use independent emergency stop if needed, verify no workers or owned links, compare external identities, then restore Carla and qpwgraph with the owner's scripts. Verify intended pairs once, defaults, levels, wet microphone and playback. Preserve the edited studio before software or data rollback. Never reset PipeWire as a cleanup shortcut.
5. Review rollback and outstanding evidence before extended use. Use two ordinary days including a restart as the first scorecard within an owner-controlled evaluation, with no timer or automatic cutover. Require no incorrect routing, unplanned recovery, audible faults, unexplained xruns or drift and owner approval of latency and workflow. Report unresolved limitations explicitly. Neither owner use nor clean reruns change public acceptance.

Defer new plugin formats, native editors, asynchronous processing, virtual-device management, external protocols, Plugin Lab and unrelated redesign.
