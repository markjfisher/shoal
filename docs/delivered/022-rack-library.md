# 022 · Rack library

31 December 2026 · R03, R04, R06, R09 · [Operating guide](../productionizing/owner.md#rack-library) · [Roadmap](../roadmap.md)

**Ready for desktop review.** Open **Tools → Rack library…** without entering a rack, or open it from the rack graph toolbar, context menu or Inspector. The movable, resizable browser replaces the permanent Inspector list. Search and arrow keys select an entry. Counts include processors inside nested racks.

## Inspect and reuse

The preview reuses the modular renderer with its own camera and selection. Fit, pan, zoom and opening nested racks operate locally. The details show boundary labels, channels, processor types and plugin names. The service catalogue index provides dependency checks by format, label, UID and binary hash. Missing, ambiguous or changed dependencies prevent insertion. A match still requires normal service validation. Browsing and importing never load plugin binaries or change trust.

**Save to rack library…** captures the selected subrack with a separate library name. The snapshot contains its internal graph, saved processor settings and boundary. Each **Insert copy** uses the existing graph edit and undo path, allocating new identities and remapping internal references. Existing copies have no link back to the library. The parent mixer, external MIDI and audio connections and session configuration remain separate.

## Files and recovery

- The existing version 1 JSON files remain under the XDG data directory in `shoal/racks`. Open and Refresh run an index scan off the GUI thread. It validates one file at a time, retaining summaries and content hashes. The browser holds the selected graph for inspection. The limits are 256 entries and 8 MiB per file.
- New names use exclusive publication. Explicit replacement keeps one previous version. **Recover previous…** previews that version and saves it as a separate copy. A damaged or missing primary with a backup gets one recovery row. Confirmed deletion removes both versions.
- Writes use the existing synced temporary file publication and per-name locks. A collection lock serialises capacity checks. Stale changes fail with a refresh prompt. Rename publishes the new name before retiring the old one. Interruption can leave an extra copy.
- Import rechecks the previewed content before saving. Export requires an unused filename outside the library. Both share Shoal's chooser and absolute-path fallback.

## Verification

- Private Sway and PipeWire in `tests/m6/library.py` exercised save under another name, duplicate, rename, export, import, replacement, recovery, search, preview, insertion, deletion cancellation and confirmation, and restart. The chooser was stubbed to cancel for path-entry coverage. A read-only source copy of the legacy Blend fixture showed Body ×2, Presence ×0.5 and Mix. Insertion kept the labelled boundary and 0.75/0.25 weights with new identities. Preview left session bytes unchanged. Deleting the private entry left the inserted graph intact across restart.
- `tests/m6/studio.py` covers grouping, library insertion, undo, session interchange, restart without the source entry, and legacy migration.
- Storage regressions cover nested graphs, custom labels, weighted cables, parameter edits, presets, sealed VST3 component/controller and CLAP state, stale and competing writers, missing and broken files, stream corruption, symbolic links and size rejection. The native state tests use fixtures.

The initial parallel suite twice hit a lock refusal on immediate reuse in Matrix Presets. A duplicate descriptor reproduced the lock outliving the writer. Both reusable libraries now explicitly unlock on scope exit, with a regression for a duplicate held across release. Session ownership locks are unchanged.

Production tests passed with 210 successes and 11 ignored. Formatting, strict Clippy and the studio feature check passed. All eight manifest hashes matched in studio kit `cab3e9bedec60fe4`.

For desktop acceptance, inspect Blend, save a separate test subrack and exercise the desktop file chooser and recovery on that test entry. Stage 4 remains pending.
