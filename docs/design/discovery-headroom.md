# Studio capacity · Stage 1 discovery

30 December 2026 · Ready for desktop acceptance · [Approved sequence](studio-capacity.md) · [Roadmap](../roadmap.md)

## What changes

Status and canvas carry a scan generation, counts, limits, trusted folder settings, up to 32 diagnostic lines of 320 characters and three capacity examples. Session processors receive exact path bindings or resolution errors for their inspectors and editors. Routine replies still include the session's own processor data. The full discovery catalogue stays in the service.

Opening the browser fetches index pages up to 256 KiB each. Search uses the local index and only visible rows are drawn. Selecting a row fetches one descriptor. The service checks remote, session, unique generation and offset. The GUI also checks format, ID, label and fingerprint. A completed scan replaces the index and clears the previous candidate. During scanning the previous generation remains browsable and insertion is disabled. The service still resolves the exact descriptor before insertion. Upgrade the GUI and service together.

Admission allows 1,024 candidate libraries, 2,048 descriptors and 16 MiB of compact probe results plus path bytes per descriptor or failure. A library that cannot fit is skipped in full. Smaller later entries may fit. **Folders & scan notes** shows utilisation and examples. Capacity warnings say which limit was reached and how many libraries were skipped. Quarantine, unreadable files, missing dependencies and changed builds retain separate diagnostics. Remove unused search folders before rescanning for capacity. Retry quarantined probes only after addressing their failure.

The derived cache has its own 20 MiB read and publication limit. Old flat caches remain readable. New caches include path hints for prioritising current session builds across restart. These only reorder candidates already enumerated under the existing trust rules. Shoal fingerprints files again, validates cached descriptors against the hash and prioritises exact session hashes for admission. No path in the cache grants permission to load code. Cache failures are reported separately. A missing cache, relocated library or new import without hints cannot guarantee discovery beyond the first 1,024 candidates. Shoal never substitutes a different build.

## Isolated measurements

Run `scripts/package-studio` then `python -Bu tests/owner/discovery.py` with the system LADSPA example plugins. The private PipeWire service hosts a real Mono Amplifier rack. The test adds 500 distinct copies of a two-class library, then seeds inert VST3 fixtures with 2,471 parameters and 510,840 compact bytes apiece in a disposable cache. These model Pigments metadata only. No vendor DSP runs. Timings below are single samples including polling, except where noted. RSS is for the service process only, in KiB. Canvas and index columns are wire bytes including framing.

| Case | Descriptors | Charged bytes | Scan ms | Canvas | Index total | Fetch and decode ms | RSS / peak |
|---|---:|---:|---:|---:|---:|---:|---:|
| Baseline, active | 62 | 332,620 | — | 44,838 | 18,051 | 7.30 | 16,088 / 16,088 |
| Separate trial, 225 new libraries | 512 | 689,920 | 2,388 | 47,056 | 163,402 | 9.33 | 19,216 / 19,216 |
| Separate trial, warm | 512 | 689,920 | 96 | 47,058 | 163,402 | 9.03 | 20,456 / 20,456 |
| 500 new libraries, cold | 1,062 | 1,126,620 | 5,288 | 47,060 | 341,163 | 14.23 | 21,884 / 21,884 |
| Warm rescan | 1,062 | 1,126,620 | 89 | 47,062 | 341,163 | 17.20 | 25,244 / 25,244 |
| One binary replaced | 1,062 | 1,126,620 | 108 | 47,062 | 341,163 | 9.37 | 27,856 / 27,856 |
| Restart with 8 large | 1,070 | 5,213,820 | 126 | 44,931 | 343,643 | 18.12 | 37,736 / 37,736 |
| Restart with 16 large | 1,078 | 9,301,020 | 224 | 44,931 | 346,123 | 18.65 | 54,640 / 54,640 |
| Restart with 32 large | 1,082 | 16,776,239 | 465 | 45,091 | 347,561 | 19.06 | 67,284 / 81,692 |
| Rescan under pressure, active | 1,082 | 16,776,472 | 1,323 | 47,383 | 347,561 | 17.46 | 95,312 / 110,328 |
| 1,024 libraries, active | 2,048 | 1,631,182 | 74 | 46,976 | 665,855 | 15.15 | 84,452 / 110,328 |

- Restart rows include service launch with a populated cache, sampled before activation. The catalogue charge is an encoded size. Memory includes decoded data, cache, old and new generations and temporary buffers. The pressure rescan peaked at 107.7 MiB. The largest published cache measured 16,836,115 bytes.
- With 32 large fixtures, 31 fit. Shoal explicitly skipped 12 libraries in total, including smaller libraries later in scan order. A refused fixture has no executable and its next uncached probe fails, accounting for the changed rescan charge. Repeated real plugin probes after capacity refusal can add scan time.
- A large descriptor response took 533,191 bytes and a median 11.4 ms over nine socket requests including Python decoding. The 2,048-row index took three pages. Routine IPC stays at 4 MiB.
- A separate debug GUI run on private Wayland with 1,062 entries measured 156 ms from opening the browser to visible results, 150 ms to enter and filter for `amp_mono`, and 99 ms from selection to the insertion button. These include automated input and frame waits. They are individual observations, not production latency guarantees.

## Regression and desktop review

The fixture read the old index during a cold rescan, rejected both stale reads after publication, checked a changed fingerprint and kept the same bound worker through rescans and overflow. Adding 600 hard links pushed 171 libraries beyond the cap. The saved amplifier still resolved and bound on restart. One extra class forced a separate descriptor refusal at 2,049 requested, leaving 2,047 after excluding a two-class library. Unit tests cover exact admission, old cache reads and oversized cache rejection.

The graphical workflow exercises search, insertion, recall and trust removal. LADSPA and LV2 failure tests cover ambiguity, quarantine, invalid bundles, changed builds and recovery. For desktop review, open an existing rack, browse during a rescan and inspect **Folders & scan notes** before and after adding instruments. Check existing editor access and sound after service restart.

Session storage, compression, worker transfers, the per-stream Surge limit and the live patching default remain separate work.
