# Native patch synchronisation · Phase 3 recovery

30 December 2026 · [Design](native-patch-sync.md) · [Phase 2](native-patch-phase2.md) · [Roadmap](../roadmap.md)

**Accepted by the owner at `00a2e4c1` using kit `be817d736bbf532f`.** Desktop Pigments testing confirmed interrupted pending edits, automatic startup with verified settings, explicit recovery and explicit discard.

The service still requires
`SHOAL_LIVE_PATCH=1` for the supervised single-instrument VST3 path. Other
configurations retain synchronous verification. Existing sessions need no
conversion. The capacity and serialisation investigation remains separate.

## Desktop check

1. Use a test rack with a known verified sound. Select another Pigments patch,
   adjust a macro and close its editor. Listen while the Inspector moves from
   **Latest changes unsynced** to **Recovery copy synced**. Editing stays live.
2. Stop the service while verification is pending, then start it again with the
   same trial setting. Expect the previous verified sound. If **verified and
   saved** appeared before stopping, expect the new sound and no recovery prompt.
3. Select the instrument and enable editing. **Verify and recover** runs the
   ordinary fresh-instance restore and render check before committing. Check
   the patch and macro, restart again and confirm they now start automatically.
4. Repeat with **Discard copy**. The verified sound and previous save stay intact.
   A quarantined rack still requires the usual restart review.

## Boundaries

- The session writer checkpoints complete captures and worker-acknowledged
  changes after 120 ms of quiet. During gestures it checks for a complete bank
  after one second of accumulated changes. A crash can lose newer unsynced
  changes or an incomplete capture. Orderly stop and session switch flush
  available changes immediately. They do not wait for a verifier.
- The coordinator serialises writes under the session lock. Each rack has
  one replaceable entry in a private `.pending-patches` file beside the session.
  The 8 MiB file limit includes the SHA-256 checksum and existing JSON snapshots.
  The atomic writer syncs file and directory without rotating the session backup.
  File sync runs on the coordinator, outside audio processing. A slow filesystem
  can delay commands or shutdown. Write errors and uncertain durability are
  reported separately. A failed final flush refuses a clean stop or switch.
- Startup loads only the verified document. Recovery checks the file, session,
  MIDI context, rate, rack and processor identities, network, plugin descriptor
  and binary fingerprint, verified bank, control values and state streams.
  Unrelated rack, mixer and layout saves can advance independently. Each action
  rereads the selected token. A changed base blocks recovery. An already
  committed copy is retired even after interruption between save and cleanup.
- An active live owner keeps its existing retry and stale-result guards.
  A recovered snapshot goes through the normal explicit state edit, including
  path revalidation, fresh verification and the session ticket. Failure leaves
  the verified session and previous save alone. A damaged file is never applied.
  **Discard damaged recovery file** clears the entire damaged checkpoint file
  only if its contents still match the reviewed failure.
- Rename and Trash include the sidecar. Duplication, exports, presets and
  automatic startup continue to use verified content. Closing the GUI does
  not transfer publication authority to a client or stop accepted work.

## Focused checks

The production Rust suite passed 149 tests with 10 ignored. It includes
changed session, binary and verified bank, damaged streams, missing controls,
oversize and injected storage failures at write, sync, rename and directory
sync. The directory failure exposes uncertain durability. The other failures
retain the old copy. These are fault injections, not physical power cuts.

The private Surge XT test in `tests/owner/instrument.py --live-patch` exercises
editor closure, verifier termination, a newer acknowledged edit at shutdown,
restart, service termination, worker loss, explicit recovery, backup retention,
superseded tokens, stale bases, interrupted cleanup and a truncated checkpoint. The `--editor` run exercises
the synchronous path. All graphical runs use private PipeWire and isolated Xvfb.

### Pigments spot check

The review kit ran four alternating native patch selections in a private service
with a disposable Wine overlay. Times are milliseconds from the click to the
canvas bank, acknowledged volume edit and durable session respectively. These
are responsiveness checks, too few for a new percentile claim.

| Selection | Live controls | Worker acknowledgement | Verified save |
| --- | ---: | ---: | ---: |
| 1 | 588 | 735 | 2,288 |
| 2 | 443 | 591 | 2,084 |
| 3 | 555 | 698 | 2,199 |
| 4 | 549 | 699 | Interrupted |

The first three edits alternated silence and audible output with no new late
blocks. Eight checkpoint operations took 2.7–3.5 ms each. For the fourth
selection, the client observed the acknowledged edit synced at 825 ms while
verification was pending and killed the private service with SIGKILL. After
restart the verified session was byte-identical to its pre-crash version.
Explicit recovery took 1,196 ms including fresh verification. The recovered
controls and both native streams matched the checkpoint exactly, and the
previous save matched the verified pre-crash session.
