# Studio capacity stage 4 · responsiveness investigation

2 January 2027 · [Plan](studio-capacity.md) · [Canvas IPC](../delivered/015-studio-ipc.md) · [Capacity](../delivered/016-session-capacity.md) · [Roadmap](../roadmap.md)

**The unrelated-control gate fails.** Under concurrent saves the copied studio took 208 ms p95 to silence a second rack. Six instruments with saved banks took 1,057 ms. In both cases the audio workers kept rendering on time. The first priority is to remove session-wide work from the control path. Keep the current file format and safety checks.

## What ran

Release kit engine `6f853aa0409c94f6`, tree `8c0aed2a`, Ryzen 9 7900X, 64 GiB, Omarchy 7.3.11-2, PipeWire 1.6.12 at 48 kHz. Private M0 server with synthetic clock and PCM, repeated MIDI notes, headless Sway with software rendering, private Xwayland, disposable reflinked Arturia prefix and actual installed binaries. Separate network, PID and mount namespaces. Session writes used private files on Btrfs. No desktop links, external devices, production writes or inherited Wine server. Some trials overlapped other isolated builds or trials on the same CPU and disk. The figures describe short, loaded runs with warm filesystem caches. They cannot certify hardware, indefinite playback or a minimum safe buffer size.

| Workload | Initial JSON | Processing |
|---|---:|---|
| Small | 6,309 B | Recording with native ZamCompX2 and LoudMax, plus independent Line control |
| Mixed | 1,315,396 B | Small plus Jun-6 V, Rev PLATE-140, Chorus JUN-6 and Pigments in two instrument racks |
| Studio copy | 2,576,454 B | All 14 racks, including Voice, master, six instruments, master strips, sidechains and extra mixer returns |
| Six | 33,656,754 B | Small plus four Pigments and two Surge XT, with five pairs of Rev and Chorus in series and ten presets per instrument |

The copy kept processor state and internal routing. We enabled outputs on the copy, removed external routes and layouts and connected probes directly. This omits desktop application discovery and routing churn. Voice initially failed in the empty test profile. Including its additional LADSPA folder in the isolated profile restored all 14 workers. All six instruments ran real DSP with nonzero metered output. Six recreates the capacity workload shape with the installed patches and Arturia effects. The 60 bank entries reuse real snapshots, so content caching helps attachment. Stage 3 used Zam effects, synthetic sizing streams and a 446,100-byte Surge component. Its 34,624,255-byte storage fixture and 638–669 ms reconstruction are separate measurements.

## Controls at the desktop quantum

Times in ms, nearest-rank **p50 / p95 / maximum**. A client moved ZamCompX2 Makeup through repeated ramps, requesting at most 40 updates/s with one outstanding preview. The preview includes a CLI ticket refresh and socket reply. A separate 20-save loop starts after ticket acquisition and ends at the durable reply. The system graph GUI was attached and another canvas client deliberately stopped reading.

| Workload | Temporary adjustment | Committed adjustment |
|---|---:|---:|
| Small, 90 previews | 8.9 / 14.2 / 17.8 | 7.3 / 11.2 / 11.4 |
| Mixed, 90 | 15.1 / 20.9 / 24.0 | 26.2 / 27.7 / 28.3 |
| Studio copy, 90 | 38.3 / 44.9 / 48.6 | 49.0 / 56.1 / 60.0 |
| Six, 30 | 139 / 158 / 158 | 466 / 522 / 565 |

A repeat of Six gave 131 / 136 / 141 for preview and 399 / 416 / 461 for save. Releasing that gesture including a fresh ticket took 424 ms. With no GUI in a pilot, save p95 was 408 ms, consistent with the previous 408–451 ms observation. Rack count alone predicts little. Compare the much smaller 14-rack copy.

For each of 20 mutes/unmutes and 20 changes between 0 and −12 dB we launched a Makeup save and started the other rack's edit 3 ms later. The first column includes ticket acquisition, queueing and publication. The second uses the monotonic callback time of the first matching Line receiver block, before any physical DAC latency. The third is an upper bound from polling applied versus requested worker sequence **after** observing PCM. The three columns share one start. Never add them. A stale ticket in a pilot was refused as intended. The client refreshes once on that specific conflict.

| Case | Durable reply | Changed PCM | Confirmed by status |
|---|---:|---:|---:|
| Small mute | 16 / 21 / 24 | 55 / 78 / 81 | 92 / 97 / 98 |
| Small trim | 16 / 21 / 22 | 50 / 77 / 79 | 92 / 97 / 99 |
| Mixed mute | 64 / 111 / 167 | 113 / 160 / 225 | 140 / 194 / 239 |
| Mixed trim | 64 / 106 / 118 | 73 / 145 / 171 | 141 / 189 / 195 |
| Studio mute | 126 / 149 / 149 | 180 / 208 / 214 | 229 / 240 / 242 |
| Studio trim | 129 / 144 / 150 | 182 / 189 / 190 | 233 / 239 / 240 |
| Six mute | 901 / 1,006 / 1,044 | 941 / 1,057 / 1,103 | 984 / 1,096 / 1,130 |
| Six trim | 927 / 1,014 / 1,044 | 976 / 1,036 / 1,068 | 1,028 / 1,088 / 1,127 |

Early small/mixed trials detected trim by block peak. Periodic source impulses can mimic a return to unity. Treat especially the mixed trim onset as approximate. The final runner uses RMS and verifies sequence advancement. Mute requires silence. Service queue high water was 2/8, with 4–5 clients of 12 and one disconnected watcher. Native queue peaks were 0–1. Increasing queue size cannot fix a single long command occupying the manager.

## Where the time goes

A separate release build traced scopes and counted process-wide Rust allocation requests with the existing test allocator. These diagnostics add overhead. Counts include other threads, omit foreign allocations and measure cumulative traffic, not resident memory. Medians across 90/90/30 previews and six saves after release. Stage totals per command in ms, with nested rows identified.

| Scope | Small | Mixed | Six |
|---|---:|---:|---:|
| Manager preview | 0.29 | 5.84 | 111.55 |
| ↳ read / parse / validate | .02 / .05 / .02 | .19 / 1.91 / 2.23 | 12.96 / 26.86 / 52.09 |
| ↳ clone draft | <.01 | .31 | 6.02 |
| Preview allocations / decimal MB | 524 / .06 | 34,199 / 7.21 | 521,191 / 192.65 |
| Manager save | 4.14 | 25.89 | 437.88 |
| Both reads / both parses | .05 / .10 | .44 / 4.02 | 25.86 / 52.13 |
| Both read validations / preflight validation / encode validation | .04 / .01 / .01 | 4.83 / 2.15 / 2.06 | 110.58 / 52.98 / 51.37 |
| ↳ graph compilation / JSON capacity accounting across those checks | — | 4.35 / 3.79 | 136.05 / 73.86 |
| Entire path check including preflight | .84 | 5.59 | 91.45 |
| ↳ canvas part fingerprints ≥30 µs | <.03 | 1.20 | 28.76 |
| Rack diff / draft clone / publication clone | .03 / <.01 / <.01 | .47 / .37 / .32 | 1.79 / 5.43 / 5.44 |
| Compact encode / atomic publication | .01 / 2.20 | .91 / 3.47 | 26.71 / 19.02 |
| ↳ write / file sync / backup including sync / both directory syncs | .02 / .77 / .71 / .92 | .16 / 1.63 / .83 / 1.01 | 4.49 / 6.68 / 1.29 / 1.12 |
| Save allocations / decimal MB | 9,429 / 1.24 | 99,006 / 24.74 | 1,366,476 / 583.19 |

[Command admission](../../src/service/manager.rs) loads and compares the full on-disk session even for a temporary value. [Plugin editing](../../src/service/manager/studio/mod.rs) clones a draft before branching to a lease. [Session validation](../../src/session/mod.rs) compiles every modular graph and serialises every modern instance for its byte charge. Preflight constructs a candidate canvas. [Publication](../../src/session/store.rs) independently reloads the saved base, then validates again for encoding. Six spent 102 ms median in that second stale check including load. Changed-draft equality short-circuited in under .01 ms. The committed view cache keys on revision and deliberately excludes drafts, so the new view is fingerprinted again on publication. No evidence points to per-preview plugin binary loading.

A 100 ms injected wait just before file sync in the disposable build moved median replies from 7.6 to 107 ms, 28.5 to 132 ms and 444 to 516 ms respectively. Six had a 635 ms undelayed outlier. Normal sync can also spike. The synchronous manager couples control traffic to these waits even while the worker keeps rendering.

## CPU, memory and GUI

Linux process CPU seconds per 100 wall seconds, so 100% is one logical core. “Idle” here means no interaction during two seconds of ongoing processing. The GUI showed the system graph. The Performance window was closed. Preview includes release. Save CPU covers the full 20-command batch with ticket refreshes.

| Case | Manager idle detached / attached | Manager preview / save | GUI preview / save | Workers + Wine during preview | Manager CPU s per save |
|---|---:|---:|---:|---:|---:|
| Small | 1.5 / 1.5 | 8 / 24 | 214 / 225 | 1 + 0 | .0035 |
| Mixed | 2 / 2 | 42 / 73 | 237 / 216 | 4 + 20 | .029 |
| Studio copy | 5.5 / 6 | 69 / 83 | 314 / 180 | 20 + 72 | .062 |
| Six | 4 / 3.5 | 91 / 94 | 73 / 37 | 15 + 65 | .503 |

The detached versus attached difference is small at rest. The GUI accumulated less than one 10 ms CPU tick in each attached idle sample. Software rendering at 2560 × 1440 uses many threads on redraw. The lower GUI CPU in Six coincides with **fewer updates getting through**. Do not compare these figures directly with the owner's smoothed 12% idle, 30% dragging and 70% release or the desktop GUI's 12%. The owner has application streams, hardware and accelerated graphics. The workload here drives the edit API and repaints a subscriber. It reproduces the service cost pattern without simulating physical slider input. [Monitoring qualification](../delivered/017-performance.md) also found rack rendering much more expensive than a quiet system graph.

| Case | Attached RSS MiB, manager / GUI / workers / Wine and bridge |
|---|---:|
| Small | 15 / 179 / 17 / 0 |
| Mixed | 30 / 190 / 66 / 3,022 |
| Studio copy | 34 / 210 / 254 / 4,132 |
| Six | 119 / 321 / 296 / 10,835 |

A repeat after contention gave proportional set sizes of 176 / 335 / 202 / 9,799 MiB respectively. RSS high-water marks were 217 / 442 / 312 / 10,900 MiB. The last two sum process maxima, which need not coincide. Shared mappings inflate summed RSS. Wine grouping uses process names in the private namespace. These snapshots exclude the test harness and transient helpers that exited between samples. No measurement of a full structural undo stack was made.

Instrumented GUI subscription reconstruction including fetch and validation took 7.8 / 26.6 / 95.5 ms at first attach for Small / Mixed / Six. Subsequent Six revisions took about 60–93 ms and around 329k allocations, 86 MB requested, even with cached parts. Identical meter views reuse the validated session. A mixed trial recorded 171 intact UI spans at 2.34 / 3.28 / 5.40 ms, including receive at 1.44 / 2.22 / 2.44 ms over 169 spans. These exclude GPU/compositor presentation. A fast local repaint cannot confirm the instrument has changed.

## Audio and startup

The runner deliberately waits for a complete cold catalogue before activating. The scan column includes process startup and this harness gate. Never interpret the sum as normal login time. Remaining columns are seconds from the activate request until a bound worker reports receiving its initial plan. Polling adds roughly one 60 ms interval plus status latency.

| Case | Launch through scan | First ordinary | Last instrument or worker |
|---|---:|---:|---:|
| Small | 1.46 | .16 | .16 |
| Mixed | 13.94 | .18 | 5.05 |
| Studio copy | 13.70 | .19 | 9.65 |
| Six | 13.85 | .34 | 20.46 |

The six-instrument sequence reached the standalone Surge at .60 s, four Pigments chains at 5.33, 9.92, 14.50 and 19.15 s and the remaining Surge chain at 20.46 s. Another run finished at 18.79 s. The first ordinary racks escaped that queue. The harness connected PCM and MIDI after readiness, so first audible sample at boot is still unmeasured. At the subsequent meter check every instrument was sounding. Two non-instrument studio racks showed zero, as can happen with synthetic input and no external routes.

| Case / frames | Captured blocks | Absolute callback interval error ms, p50 / p95 / max | Highest reported render ms | Late / XRuns |
|---|---:|---:|---:|---:|
| Small 1024 | 614 | .016 / .162 / .715 | .52 | 0 / 0 |
| Mixed 1024 | 816 | .010 / .079 / 1.441 | 3.05 | 0 / 0 |
| Studio 1024 | 1,070 | .028 / .499 / 2.230 | 6.14 | 0 / 0 |
| Six 1024 | 3,034 | .016 / .241 / 2.075 | 5.80 | 0 / 0 |
| Mixed 256 | 3,231 | .007 / .066 / 1.871 | 3.27 | 0 / 0 |
| Mixed 128 | 6,655 | .003 / .020 / 1.069 | 2.33 | 0 / 0 |

Clock-indexed receiver positions, rate and duration stayed continuous. The interval error includes scheduler and graph effects. The render peak is the largest worker report, not an end-to-end graph sum. A repeat under host contention reached 13.92 ms render and 3.99 ms worst interval error on Six, still inside a 21.33 ms period for render. That run also took 1,430 ms p95 to mute in PCM. At 128 frames the 2.67 ms period leaves little margin. Full fan-in at 256 produced recurring PipeWire test mixer buffer warnings. Reduced-quantum table runs monitored one output per worker to avoid this confound. The workers still rendered the rack plans. No recommendation to lower the studio quantum follows from these short trials. At 256 / 128 the mixed mute reply p95 was 70 / 101 ms and trim 102 / 106 ms. Worker confirmation after PCM remained above 100 ms for both.

## Native changes, recovery and the second control bottleneck

With the explicit live capability on, opened Jun-6 V, Rev PLATE-140, Chorus JUN-6 and Pigments together. Alternated two real Pigments selections ten times in each of two fresh mixed runs. After each valid worker program revision, issued a generation-bound Master Volume change, waited for the edit counter to advance and toggled Line mute while fresh-instance verification continued. Bridge CPU with four editors open reached 182–196% versus 14–19% with editors closed on this software display.

| 20 supported changes | p50 / p95 / worst ms |
|---|---:|
| Click to valid live revision | 512 / 668 / 829 |
| Click to effective edit confirmed by worker | **605 / 765 / 971** |
| Independent Line mute request to durable reply | 34 / 65 / 77 |
| Click to verified save | 2,080 / 2,645 / 3,297 |
| Recovery checkpoint alone | 5 / 9 / 12 |
| Fresh verification alone | 1,218 / 1,446 / 2,275 |
| Final publication alone | 30 / 52 / 62 |

The live path met the sub-second objective on this pair. At about 400 ms after the unrelated reply, all ten low settings (0.25) gave output peaks .0123–.0158 and all ten high settings (0.65) gave .163–.179. These are timed worker acknowledgements with subsequent signal corroboration, not acoustic onset measurements. In the second run the ten unrelated applied-sequence observations took 90–154 ms including polling, so reply time alone would overstate responsiveness. Five rapid clicks 100 ms apart reached verified save 1.95 and 2.37 seconds after the burst. Earlier pilots missed the scaled arrow or waited for an intermediate revision after it was superseded. The final test separates settled changes from burst convergence. The 20 observations cover neither arbitrary patches nor the six-instrument workload.

After closing editors, set 0.43, waited for a recovery checkpoint and interrupted verification with an orderly service stop. Restart used the byte-identical verified session. Explicit recovery restored 0.43. Saving a preset, changing to 0.15 and recalling the preset restored 0.43 again. Recovery took 1.17–1.25 s, including 1.12–1.20 s of verification. Preset recall took 5.00–5.44 s, reproducing the earlier 5.45 s. The first restart had no probe links. The second reconnected probes but logged PipeWire mixer buffer warnings during reconnection, so these numbers concern management and saved values only.

The strict probe stops accepting buffers across a deliberate driver-position gap. A final check started a new recording after restart and completed 381 continuous receiver blocks without those mixer warnings. Recovery took 1,160 ms and recall 4,979 ms. Both again rejected a concurrent preview. A small repeat with the final RMS detector measured 80 / 57 ms p95 to changed PCM for mute / trim. Applied status was observable by 103 / 99 ms p95, close enough to the target to warrant direct dispatch timestamps.

**Four unrelated Makeup previews were refused** in 13–18 ms during these two recoveries and two recalls. The [global capture guard](../../src/service/manager.rs) returns “Preparing plugin” while a synchronous helper owns a draft. This is independent of disk speed. A refusal is a failed operation regardless of its latency. Background live verification already permits unrelated commits. Keep [verified-only startup and pending recovery](native-patch-phase3.md) and the synchronous fallback intact.

## Recommended order for review

1. **Make previews proportional to the edited control.** Verify the exact on-disk base with a bounded streaming comparison against the accepted bytes or a cached digest. Retain the full validated comparison on mismatch, including semantically equivalent reformatting. Bind proof to the actual opened session and revision. Never trust mtime alone. Resolve the address against the immutable validated processor and check bounds, ownership, feedback, lease and revision before dispatch. Skip building a mutable session for temporary edits. Recheck disk and authority before publication. A full-file read still costs time, so benchmark this first.
2. **Reuse evidence within one durable transaction.** Validate and charge each exact processing configuration once. Bind compiled checks to graph, ports, mixer, plugin signatures, state and controls. Use unchanged immutable parts across revisions only with demonstrated equivalence. Keep aggregate limits, uniqueness, feedback and external path checks global. Avoid re-encoding unchanged presets to count them. Share validated draft, encoded bytes and preflight fingerprints with publication when all inputs still match. Retain the final stale-file check, fsync, backup, directory sync and uncertain-write handling. Four validations and two decodes dominate the observed costs.
3. **Separate a working control from slow management.** First test allowing independent temporary operations during capture. A durable concurrent edit requires a fresh merge or rejection of the old draft. Never simply drop the guard. If measured p95 still fails, prepare one immutable revision off the manager with one bounded coalesced successor. Keep a single ordered publication authority. Recheck session, processor identity, live revision, permission and worker generation before committing. Preserve cancellation, rollback, undo, final-value delivery and explicit pending versus durable status. Requalify mute and volume during injected storage stalls, helper failure, verification, recovery and client loss.
4. **Then address revision fan-out.** Reuse validated unchanged parts in the GUI, coalesce superseded views and measure actual rack redraw and undo retention. Preserve hash checks and the 4 MiB frame limit. Profile the 5 s synchronous preset path separately before changing helper lifetime. Keep progressive startup and fresh verification. Defer format changes, compression, broad parallel loading and live default changes.

For eventual performance use, steady audio, fast control application and dependable recall are separate properties. Current control stalls can span dozens of periods, even at 1,024 frames. Preload performance-critical instruments and qualify already-running changes separately from cold loads. No separate live-performance target document was present in the reviewed tree. This assessment uses the two approved gates and treats tighter live requirements as guidance. Stage 4 stays open pending improvements, sustained tests on real hardware, distinct large banks, structural undo pressure and direct input-to-paint timing. Stage 5 remains separate.

## Reproduction

Use [the owner runner](../../tests/owner/stage4.py) from the repository root with a staged release kit and a **private** copy of the January studio fixture at `target/s4/source`. The copy, Wine data and plugin binaries are excluded from Git. This test assumes the owner's rack order, plugins, paths, Btrfs reflinks, 75% Pigments skin, PipeWire development tools, Bubblewrap, Sway, Xwayland, Mesa software rendering, Pillow and XTest. Inspect the fixture assertions before reusing another session. The wrapper creates temporary private runtime and storage directories and requires fresh PID, network and mount namespaces. Never invoke the inner program directly.

```bash
for workload in small mixed studio six editors
do
    bash tests/owner/stage4.sh "$workload" 1024 || exit 1
done
for frames in 256 128
do
    bash tests/owner/stage4.sh mixed "$frames" || exit 1
done
```

For diagnostic attribution only, generate a [throwaway build](../../tests/owner/stage4_profile.py). The source anchors are specific to this revision. Keep these binaries outside the kit. Trace fields are PID, scope, elapsed microseconds, allocation count and allocated bytes. Group manager scopes between rack preview and command completion, excluding release and the six injected-delay saves from normal publication medians. Sum repeated subscopes within each command before taking medians. Discard malformed interleaved stderr rows. CPU rows print percentage, RSS MiB and process count. Timing arrays print count, median, p95 and maximum.

```bash
python3 tests/owner/stage4_profile.py
(
    cd target/s4/profile || exit 1
    cargo build --locked --offline --release --features production &&
    cp target/release/shoal shoal-engine &&
    cp target/release/shoal-ladspa .
) || exit 1
for workload in small mixed six
do
    bash tests/owner/stage4.sh "$workload" 1024 target/s4/profile || exit 1
done
```
