# 023 · Studio capacity 4A · Temporary adjustments

2 January 2027 · R04, R05, R08, R12 · [Investigation](../design/studio-responsiveness.md) · [Roadmap](../roadmap.md) · [Live performance vision](../design/live-performance.md)

**Ready for desktop review.** Try a sustained Makeup drag on Recording with the other instruments playing. Check the sound during adjustment, release to save and reopen to check the final value. Compare service CPU during movement separately from release. The save on release remains synchronous.

## What changed

Previously every plugin preview loaded and validated the entire file, compiled unrelated graphs, charged every modern plugin and cloned the whole session to change one scalar in a disposable draft. The manager now resolves the rack, processor and port against the validated base. Preview and commit share the same range and write-access checks. Native metadata keys are compared by reference. Only the lease receives the temporary value.

For mixer and model previews the service exercises the existing typed setter on a copy of the target rack's DSP plan. It can only update existing slots. It checks stereo pairing, continuation, values and addresses there. Topology, saved values, resource charges and compiled shape stay fixed. Feedback still uses the current observed graph and the service checks the committed canvas with its existing lease reserve. Neither path needs to compile or fingerprint the studio for each sample.

The locked editor retains the exact bytes accepted on open or successfully published on create or save. On a preview the service reopens the configured regular file, compares it in 64 KiB chunks and checks EOF. A mismatch requires a full bounded decode, validation and semantic equality check. Only an equivalent rewrite can refresh the proof. A stale or corrupt file rejects the command. Publication failure leaves the prior proof intact and uncertain durability freezes writes. This retains the previous point-in-time check against external edits, including in-place changes with restored timestamps. As before, a non-cooperating writer can change the file after the check. Saving rechecks it independently.

This trades one retained document per editor (at most 80 MiB) for bounded scratch space during previews. **One linear read remains** to prove content equality. File identity and timestamps alone cannot establish it. A cold or slow filesystem can still delay the manager. No changes to the file format, 4 MiB IPC limit, command tickets, worker ownership, expiration, rollback, live program protection, verified startup, pending recovery or audio callback.

## Paired release measurements

The [Stage 4 runner](../../tests/owner/stage4.py) exercised the original release kit (`6f853aa0409c94f6`) and the new kit in turn. Same private fixture and plugin roles as the [original comparison](../design/studio-responsiveness.md), at 48 kHz and 1,024 frames. Small has two native racks. Mixed adds Jun-6 V, Rev, Chorus and Pigments. Studio is the 14-rack private copy. Six runs four Pigments, two Surge XT and ten Arturia effects with 60 repeated preset snapshots. All use real DSP. The banks model storage load. External desktop routes were excluded.

Each run requested 90 ZamCompX2 Makeup updates, one at a time, capped at 40 Hz, with GUI attached, an unread canvas client and continuous test audio. Six previously sampled 30. Nearest-rank p50 / p95 / maximum in ms. Total includes a fresh CLI ticket. Command starts after that ticket and ends at the socket reply. Both measure service acceptance. Neither times the first changed sample.

| Workload | Total before | Total 4A | Command before | Command 4A |
|---|---:|---:|---:|---:|
| Small | 9.91 / 17.24 / 18.13 | 9.69 / 14.49 / 18.36 | 3.72 / 8.09 / 8.71 | 3.53 / 7.75 / 8.24 |
| Mixed | 15.74 / 21.25 / 23.78 | 10.68 / 17.67 / 18.94 | 8.16 / 11.85 / 12.73 | 2.79 / 6.97 / 7.27 |
| Studio | 29.58 / 33.54 / 37.62 | 14.46 / 18.85 / 19.18 | 11.64 / 15.54 / 19.30 | 1.67 / 5.52 / 6.21 |
| Six | 136.98 / 206.05 / 218.21 | 32.41 / 34.52 / 38.42 | 111.25 / 168.93 / 180.45 | 7.81 / 10.16 / 13.95 |

CPU is process CPU time as a percentage of one logical core during movement only. GUI includes software rendering. Host CPU and disk were shared with other private runs or builds in some trials. CPU ms/update includes normal service traffic, ticket generation and idle time spent processing between events. Short intervals have 10 ms CPU accounting granularity. Small shows no reliable CPU win.

| Workload | Service % before → 4A | CPU ms/update | GUI % | PCM blocks per path |
|---|---:|---:|---:|---:|
| Small | 7.1 → 8.0 | 1.78 → 2.01 | 214 → 212 | 105 → 104 |
| Mixed | 43.9 → 23.1 | 11.0 → 5.8 | 243 → 239 | 105 → 105 |
| Studio | 68.0 → 47.4 | 20.7 → 11.9 | 344 → 341 | 127 → 105 |
| Six | 91.3 → 65.0 | 136.6 → 20.6 | 78 → 251 | 630 → 133 |

Six delivered 90 updates in 2.86 s instead of 13.46 s. It still fell short of 40 Hz including the ticket. The GUI consumed more CPU per second as requests accelerated. Its CPU per update fell from about 117 to 80 ms across rendering threads. Service PSS after release rose from 152.0 to 183.3 MiB for Six, consistent with retaining 32.1 MiB of JSON. The single Six release took 432 ms before and 423 ms after including ticket acquisition. A single observation cannot establish a save improvement.

In all eight paired runs the adjusted and independent Line probes recorded finite, nonzero RMS for every complete block during movement. Workers reported zero late blocks and XRuns. Six receiver callback interval error p95 was 0.323 ms before and 0.057 ms after over the full captures. Differing run lengths and shared host load preclude attributing jitter changes to this patch.

## Where work remains

Separate instrumented release builds used the existing process-wide Rust allocation counter. Values are medians per manager adjustment, excluding the CLI ticket and release, with 88–90 intact command records per case after dropping interleaved stderr. Counts include concurrent service activity. Allocation bytes are cumulative traffic. Identity timing includes open, reads and comparison on warm files.

| Workload | Allocations before → 4A | Bytes before → 4A | Manager ms before → 4A | Identity ms p50 / p95 / max |
|---|---:|---:|---:|---:|
| Small | 524 → 171 | 55,586 → 19,406 | 0.278 → 0.110 | 0.014 / 0.019 / 0.026 |
| Mixed | 34,199 → 216 | 7,207,471 → 23,000 | 5.296 → 0.300 | 0.180 / 0.261 / 0.959 |
| Studio | 71,177 → 404 | 15,220,260 → 47,922 | 10.857 → 0.450 | 0.317 / 0.410 / 0.488 |
| Six | 521,191 → 302 | 192,646,093 → 43,916 | 133.138 → 4.477 | 4.253 / 5.066 / 5.641 |

No manager parse, compile, charge, draft or fingerprint scopes appeared between successive 4A adjustments. Median allocation count inside the comparison was zero. Six still reads 33,656,754 bytes per update, about 3.03 GB across 90 updates. The separate `rack-preview` ticket request still builds a report. During movement its median manager cost was 0.28 / 1.65 / 3.39 / 5.29 ms and 0.48 / 1.50 / 3.52 / 4.55 MB respectively. These costs scale with report contents and graph size. The CLI also launches a process. Avoid inferring desktop drag rates from this loop.

## Safety and repeatability

- Storage tests cover same-length edits beyond the first chunk with restored mtime, replacement, reformatting, trailing corruption, truncation, deletion, successful save, reopen and injected write, sync, backup, publish and directory-sync failures.
- The private service refused changed or corrupt data, a replayed ticket, a competing lease, an out-of-range value and an unknown port. It accepted equivalent formatting and released the lease on disconnect without altering the file. The four-output rack master test checked temporary trim against PCM, unchanged disk during preview, commit, mute, bypass and restart. The service QA model exercised capacity, lost acknowledgement, failure, recovery and a stalled reader.
- Production Rust suite passed 212 tests with 11 ignored. Formatting and strict Clippy passed. The ordinary Small contest still ran 20 saves and 20 each of concurrent mute and trim. Durable reply p95 was 23.4 and 32.3 ms respectively. This does not qualify the other workloads.
- During an earlier overlapping baseline run the studio copy's Surge worker exited with status 8 at startup. All 14 started on retry. An earlier Six baseline also logged PipeWire mixer buffer warnings. Neither event proves a preview failure. These short runs cannot establish hardware stability or rule out clicks.

Use the [private runner prerequisites](../design/studio-responsiveness.md#reproduction) and a private copy of the same fixture. Stage each release kit in its own directory. For baseline diagnostics generate the instrumented tree from `7830913f` and include `tests/m0/{fixture,client}.conf` under the same paths there. The revised generator copies those files automatically. Run both trees with the updated runner.

```bash
for workload in small mixed studio six
do
    for kit in target/s4/before target/studio-kit
    do
        bash tests/owner/stage4.sh "$workload" 1024 "$kit" --gesture || exit 1
    done
done
bash tests/owner/stage4.sh small 1024 target/studio-kit --gesture --check-preview
```

Repeat with the diagnostic binaries in a directory named `profile`. Group intact service PID rows for `rack-plugin-adjust`, `identity` and `rack-preview` separately. Leave diagnostic binaries out of the kit.

**Review boundary.** 4B addresses durable work. 4C still needs explicit control isolation under slow storage, verification, recovery and plugin preparation regardless of faster previews. The under-100 ms p95 unrelated control target and sub-second effective live editing target stand. GUI reconstruction and structural undo remain in 4D, sustained and hardware qualification in 4E.
