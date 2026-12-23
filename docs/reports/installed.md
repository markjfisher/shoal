# Installed owner studio · private qualification

**22 December 2026 · implementation 6ed7b9cc · ready for owner review.** The moved installation passed the integrated private runner. Qualification evidence is partial for the full [approved matrix](../productionizing/README.md#4-acceptance-and-handover). The long signal run and the final package replay are distinct below. No desktop installation, migration, service enablement, hardware activation or changes to Carla or qpwgraph took place.

[Installation, startup, owner checks and rollback](../productionizing/owner.md) · [Desktop baseline](owner-transition-baseline.md) · [UI priorities](../history/ui-review.md)

The local kit is `target/shoal-5e948485e84ed1fd.tar.gz`, SHA-256 `eaa0d9ea18a192cb75f71a829c4e0ec870333cb48bc28e1d47efcbc110a23799`. Keep it before cleaning target. The versioned prefix contains the launcher, engine, plugin helper and optional disabled unit. Python 3.11+ is required. The installed path uses a single service with automatic validated activation, full supported controls and independent GUI windows. There is no studio pin, route allowlist or separate arm command in this workflow. Starting authorises audible processing. Review the selected document and current graph first.

## Revision 348 and reusable library

Before rebuilding, copied the working profile, release, trial evidence and local Shoal configuration, data and state to `~/shoal-backup-348-BJTgtc5L` with private permissions. Compared source and destination and verified the 82-file SHA256SUMS manifest. The source studio remains byte-identical. Its SHA-256 is `5c424c0082096360187aa47b040a53f5cc4b9e09132c6c3e0209e4ae2ff21126`.

- Read-only inventory found schema 3, UUID `296bb101-746b-553e-bda1-ae1f07b7b125`, five racks, five plugin instances, 41 routes including both browser channels, 24 nodes, 23 positions and two named views. Migration on copies retained the session bytes including IDs and processing. Keep the previous version, holds and UUID camera together. No schema rewrite is necessary on migration.
- `~/.config/shoal/racks` contained **Blend**, SHA-256 `4a6c83f471bbd451ff2489ff28e77ad31732ccf1f4e5719abce4669878f97787`. The XDG data library had no entries. `SHOAL_PLUGIN_CONFIG_HOME` was unset and the old launcher override had no library. The backup has the same Blend. Migration consolidates into one active data library under `~/.local/share/shoal/racks`, archives legacy entries with a journal and publishes the TOML default last. The local LADSPA and LV2 preferences retain `~/audio/plugins/ladspa` and `~/audio/plugins/lv2`. Imported documents cannot add trust.
- Disposable roots exercised all three sources with three distinct templates, identical duplicates, conflicting files, locked writers, permissions, invalid manifest, partial publication and retry. A repeated migration left unchanged files alone. The file-size limit test simulated failed writes. Real disk exhaustion and power loss were not induced. New, Save As and import produced independent session IDs. Selection, export and overwrite protection were checked. The archive was extracted and installed to an alternate prefix and removed with user data intact.

## Lifecycle and live use

The final runner used a fresh private prefix in `target/qualification-AruMOepP`. Local logs are under `target/installed/`, especially `checkall.log`, `inventory.log`, `life5.log` and `candidate/`. The release binaries ran outside the checkout with disposable XDG roots and private PipeWire substitutes for hardware.

| Area | Demonstrated |
| --- | --- |
| Start and stop | Three or more cycles including restart, competing starts, one manager, five workers, all 39 fixture routes satisfied. Config and session overrides, restore disabled, missing config, wrong fixture grant, stale instance metadata, stop after config edit, foreground exclusion and SIGTERM. Clean release retained external baseline. |
| Windows | Two attached clients, forced window exit with advancing worker clocks, same PIDs and link serials. A stopped service can be started from the terminal. The optional unit passed static verification with the test prefix. No user manager job was started. |
| Changes | Live LADSPA insertion, move, setting and removal on Voice, stale refusal, explicit schema upgrade before LV2 RNNoise insertion and threshold edit, mixed-format processing. 100 commits confirmed applied with an unread watch client. Adding a spare Line input replaced exactly one worker and four related links. |
| Recovery | Missing or fingerprint-changed processor held Voice while healthy paths continued. Intentional holds survived restart. Missing endpoint and return tested. Emergency termination prevented immediate restart. Explicit recovery held racks and paused routes for review. |
| Destinations | Ten targeted player recreations with named and numeric targets and a changed Null ID. Exactly one managed Desktop pair alongside the external Null pair each time. Concurrent default and Discord-targeted streams sharing identity stayed separate. Narrowing scope withdrew only eligible owned additions. |
| Routing regression | Overlaps, stream retirement during creation, stale replan, independent channel loss and repair, owning-client fallback, preserved Null, temporary patching, guarded external removal and persistent divergence. A stale second narrowing request was refused. The test now observes settlement before the next edit. |

A declared destination requires explicit opt-in for that specific stable target. Old rules continue to match default playback. Ambiguous evidence leaves one-time patching available. The private player is a stand-in for Omaview. Explicit Discord playback and Chromium defaults still require observation on the actual desktop.

Private Sway tests used software rendering. Two installed clients checked attachment. The scripted interactions used the QA build for event injection and dispatch barriers. They covered stationary double-click, editable input gain and trim, save on close and reopen, repeated recall of two bookmarks in view mode with Views staying open, scope review and two paused channels above 39 healthy routes. Session selection and file transfer are available via CLI. Desktop dialogs and accelerated performance remain deferred.

[Attached](installed/attached.png) · [Views](installed/views.png) · [Mixer](installed/owner-mixer.png) · [Scope](installed/scope.png) · [Review](installed/review.png)

## Signal evidence at 48 kHz / 1,024

The synthetic studio replica used 15 inputs and 14 scored outputs. Its 39 routes omit the two dynamic browser intentions. Processing values were compared at binary32 precision against the working studio. The fixture hash was `192889e20a3c9d925e6cc0c216b0e3e373eabd8c21ca13ab19a0751997527ee7`.

| Run | Wrong samples | Maximum absolute error | Full driver p99 / max ms |
| --- | ---: | ---: | ---: |
| Final kit, matched native control, 128 blocks | 0 | 2.98e-8 | 0.3078 / 0.3804 |
| Final kit, supervised, 128 blocks | 0 | 2.384e-7 | 0.7322 / 0.9857 |
| Earlier production build, ten minutes, 28,125 blocks | 0 / 403,200,000 | 3.5763e-7 | 0.9172 / 2.6323 |

No incomplete cycles, xruns or deadline misses in these nominal windows. The moved-kit repeat also had zero wrong samples on both short paths. The long run included trim, mute, restoration, application changes and two GUI kill/reopen cycles. Peak amplitude was 0.87808 and worst driver headroom 18.701 ms. Source and receiver callback p99 / max were 42.339 / 795.505 and 7.925 / 130.824 microseconds respectively. Worker render maxima in ms were Voice 2.306, Line 0.516, Master 0.500, Chat mic 0.541 and Recording 0.434. Per-worker p99 was unavailable.

Across 360 seconds workers used 4.339% of one core and summed RSS 61.543 MiB. Meter age over 100 polls was 46.104 ms median, 74.422 ms p99 and 75.638 ms maximum with four repeats. Speech correlation estimated 3,074 samples (64.042 ms) including a driving monitor cycle. RNNoise had reported zero latency in prior testing. Correlation was descriptive only. No signal alignment tolerance was added.

The ten-minute run predates final launcher, scope, UI and LADSPA insertion preparation refinements. The steady renderer was unchanged. The 100 applied edits ran separately. This is **not a ten-minute run on the final archive**. Local evidence includes `long.log`, `measure.log`, `soak/` and the final short replays in `candidate/`.

## Injected faults on the final kit

| Injection | Quarantine upper bound ms | First replacement output ms | Healthy blocks correct | Incomplete cycles |
| --- | ---: | ---: | ---: | ---: |
| Worker death | 19.268 | 321.506 | 58/58 | 0 |
| Callback stall | 777.312 | 1086.884 | 95/95 | 35 |
| Invalid output | 34.100 | 332.666 | 59/59 | 0 |

**Process containment, unrelated signal continuity and controlled recovery passed. Shared scheduling isolation failed during the stall.** All 35 incomplete cycles were attributed, 14 late by duration. Old links were gone by 760.938 ms. Healthy PIDs, generation, applied state and links held. Required target blocks matched, with no automatic dry path and explicit replacement under a fresh generation. The integrated repeat also passed the [synchronous contract](../milestones/D5-synchronous.md). Recovery does not erase scheduling disruption.

## Regression record and limits

- Production cargo tests passed 67 with four ignored. Three ignored release helper tests then passed serially, including native PCM, irregular handover and allocation/reclamation checks for flat and nested edits at both quanta. One ignored case remains outside this run. Clippy with warnings denied, formatting and studio feature check passed.
- M0, M2 service, M3 C4 (14 cases), owner streams, daily and desktop interaction checks passed. C4 initially lacked the muted QA helper beside the test binary. Supplying the helper corrected the harness. An incomplete synthetic device snapshot correctly prevented Live. The endpoint-return case used actual fixture removal instead.
- Reproduce with `scripts/package-studio` and `tests/production/check.sh ~/shoal-backup-348-BJTgtc5L` on this development machine with existing M5 and D5 fixtures, Carla reference and local plugins. Append `soak` for the long run. The script uses a fresh prefix. Keep the reviewed archive separately before repackaging.
- **Incomplete coverage** includes every live nested-copy and undo permutation, injected publication and persistence failures for each edit class, full data rollback on a used desktop and an actual systemd-managed run. Earlier component evidence remains applicable within its original scope. No blanket live qualification is claimed.
- **Owner gates remain open.** Verify Clarett ERR deltas against Carla, Discord settings transitions, consenting two-way conversation, actual mixed recording and transcription, Omaview, accelerated interaction and verified rollback before extended use. No two-day evaluation has started. Public D5, historical /256 failures, transient churn, clock discontinuities and PipeWire dependencies #5667, #5672 and #5673 remain unchanged.
