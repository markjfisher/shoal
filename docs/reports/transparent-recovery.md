# Daily replacement · 22 December 2026

The [desktop review](installed-daily.md) established that restoring every rack and channel manually after an interruption was unnecessary. This candidate restores healthy intent on the next normal start. The installed studio remains on its previous build pending [owner handover](../productionizing/owner.md#upgrade-the-existing-daily-installation-after-approval).

## What to expect

| Situation | Behaviour |
| --- | --- |
| Interrupted service | Start validates the studio and matching marker under the writer lock, checks the current server and replans against fresh endpoints. A conflicting marker blocks startup. |
| Application absent | Its route waits for a match. External links keep their ownership. A lost server invalidates pending automatic link work. |
| Paused route, divergence or unconfirmed explicit edit | Review the affected path in Routes. Resume when the connection is wanted. Other paths continue independently. |
| Deliberate rack stop or worker fault | A separate hold records the affected rack. Restart that rack after review. Existing legacy holds remain because their cause cannot be inferred reliably. |
| Service stopped or restore disabled | No automatic launch. The configured restore policy still applies. |

Recovery does not rewrite the studio or rotate its previous save just to restore live bindings. Corrupt state, ambiguous identity and feedback checks still require resolution. A server outage alone does not put every rack into persistent quarantine.

## Everyday controls

Sessions can create, preview, copy, import, export and recover documents while the attached studio keeps running. Copies have independent identities. Export uses the saved revision. Switching the live studio remains an explicit restart. File selection uses an asynchronous Zenity dialog with an absolute path fallback.

Routes puts exceptions first and separates waiting paths from live matches. Inspect individual channels and ownership counts before choosing Resume or Forget. Inspector text and machine identifiers support copying. The interface scale is separate from graph zoom. Raised cards and their wires share stacking rules for drawing, selection and hit testing. Mixer and rack boundary labels have updated alignment.

## Evidence and limits

- Private installation of payload `3e1a4e43da90a2e1`. After emergency exit the healthy fixture returned with five rendering workers and 41 links. Session and previous save retained their bytes and timestamps. Mismatched markers were rejected.
- A deliberate stop, a killed worker, a route pause and an interrupted edit marker survived restart independently. Releasing those decisions restored 41 links. Normal stop preserved the original external graph.
- Transient client retirement left all five workers advancing. Actual private server loss inhibited processing and allowed disconnected shutdown. Ten player recreations each produced one external Null stereo pair and one managed Desktop pair. An explicitly different destination stayed separate.
- Production Rust tests passed 71 with four ignored. Clippy passed for production binaries. Private Wayland document and session checks covered saved copies, cancellation, overwrite protection, repeated view recall, layout restoration and close decisions. The chooser used a test substitute.
- Confirm actual desktop file selection, focus return, clipboard transfer, scaling and accelerated meter responsiveness in ordinary use. No pressure campaign or hardware activation was performed. Transcription and longer driver continuity remain owner observations. Historical failures and public D5 status are unchanged.

Local archive `target/shoal-3e1a4e43da90a2e1.tar.gz` contains the `daily-kit` directory. SHA-256 `1ef0f64ef7629b868f5b5670cb36695e0db437cf824fe68fcffa730a7595a4dc`.
