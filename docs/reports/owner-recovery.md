# Owner preview · recovery correction · 21 December 2026

**Subsequent decision.** The owner accepted the fully inhibited setup exception and authorised a supervised trial of the recovery pin. Stage 2 uncovered a microphone level mismatch. See the [Voice revision](owner-voice.md) before proceeding. Original verdicts below are unchanged.

**Private verdict — held for owner review.** Recovery and the ten-minute studio run passed. A separate short studio run missed one shared driver completion during inhibited setup. The strict startup assertion remains failed. Keep Carla active. No desktop authorisation.

[Approved private contract](../milestones/owner-preview.md) · [Synchronous scoring](../milestones/D5-synchronous.md) · [Studio and previous verdict](owner-preview.md) · [Trial runbook](../owner-preview.md)

## What failed and what changed

The [earlier incident](owner-preview.md#blocking-incident) had no predicate trace. The same two-rack exercise now records the exact decision in [invalid output](owner-recovery/r-invalid.log), [death](owner-recovery/r-death.log) and [stall](owner-recovery/r-stall.log). Both links in all three restarts took the new branch. The log is reached only when **all earlier wire checks failed** and the narrowly checked creation matched.

1. A changed worker generation makes the original approved edge set incomplete. The supervisor therefore checks the unchanged rows and all visible wires.
2. On replacement input #133 and output #138 the new link token was absent from both the old approval set and the service's confirmed ownership set. A protected capture or replacement rack endpoint also ruled out an unrelated client wire. The registry had published the exact pending link before the checked creation completed. The former all-wires test therefore revoked every worker. This explains the reproduced ordering. The historical trace itself cannot retrospectively prove its exact branch.
3. The corrected gate (`abf9095b:src/service/manager/muted/owner.rs`) keeps the unaffected grants when **one** pending single-leg create, its interrupted-transaction marker, exact route, current server and replacement binding, unchanged opposite endpoint, single observed token and feedback checks agree. It records the waiting token. A duplicate, different endpoint, unrelated wire, removal, stale generation or conflict gets no such exception. There is no waiting timer.
4. The candidate link confers no ownership or render grant. Original creation confirmation, divergence handling, generation checks and explicit fresh arm remain in force. The service-wide armed flag can stay true for surviving workers. Check individual render permissions. Each test rejected a pre-fault arm token and checked the replacement inhibit before a fresh decision.

No changes to the audio callback, plugin host, synchronous scheduling, desktop profile or durable document format. The [release manifest](owner-recovery/release.txt) pins the corrected supervisor, identical worker and original studio and plugin hashes. All new audio tests used disposable verified M0 fixtures only.

## Containment at 48 kHz / 1,024

The [clean control](owner-recovery/r-clean.score) and three injections used two independent capture lanes. The fault plugin inverts its input before a half-level send. This distinguishes dry leakage. A second rack sends half-level non-inverted audio to an independent monitor and receiver. The trigger is a fixed two-sample marker at source block 24. The capture monitor drives, so the first affected obligation is block 25. Times are from that cycle start. Quarantine includes observed worker exit and reap. Times are upper bounds observed by the client.

| Private exercise | Old links gone | Quarantine | New output active | Re-arm requested | Correct healthy blocks | Incomplete cycles |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [NaN](owner-recovery/r-invalid.score) | 50.04 ms | 74.91 ms | 372.42 ms | 430.81 ms | 61/61 | 0 |
| [SIGKILL inside plugin](owner-recovery/r-death.score) | 0.60 ms | 5.54 ms | 302.99 ms | 369.40 ms | 58/58 | 0 |
| [Blocked callback](owner-recovery/r-stall.score) | 783.74 ms | 787.22 ms | 1,076.78 ms | 1,143.32 ms | 94/94 | 36 |

- **Process isolation passed.** Only the injected process failed. The independent PID, generation, verified binding, service link serials, render permission, requested and applied sequences and application frame remained intact through quarantine, absence, restart, re-arm and resumed processing.
- **Unrelated continuity passed.** Every eligible healthy sample and cycle matched. No peer overruns, receiver deadline misses, clock gaps or extra xruns. Driver starts and actual receiver deadlines are checked independently of shared completion.
- **Shared scheduling was disrupted during the stall.** All 36 incomplete notifications on driver 17 cover consecutive obligations 25–60. Only 17 exceeded the nominal period by raw start-to-completion subtraction. Recovery completions near the next tick do not erase the other 19. Each pre-recovery snapshot shows three outstanding contributions, worker 132 running or triggered, downstream monitor 94 and receiver 149 each waiting for one input. Producer 144, peer 135, monitor 99 and witness 154 were finished with zero pending work. All misses preceded detachment. The driver completed subsequent cycles while the rack was absent. The synchronous attribution requirement passed. Uninterrupted shared scheduling failed.
- **Controlled recovery passed.** The active stall triggered the callback watchdog within 2 s. All three cases detached and reaped within 5 s. No automatic restart. The old ports and links disappeared. The receiver recorded zero output on the affected path when delivered under inhibit. The stall prevented delivery during 36 incomplete cycles. Those are gaps, never counted as silence. The first returned block was silent. While disconnected, that monitor drove its own clock and supplied 15, 14 and 13 verified silent blocks respectively. On return to driver 17 the oracle checks the original source ordinal and the applied unmute ramp. First restored audio was at blocks 49, 45 and 82 respectively. All delivered samples matched.

The [replay](../../tests/owner/replay_fault.py) checks the recorded dependency graph on each missed obligation. [Eight altered evidence checks](owner-recovery/regression.txt) exercise rejection paths. The privately instrumented server was reused solely for these attribution checks. This bounded set does not replace the original public D5 campaign or change any historic result.

## Approved studio

The unchanged matched transport control, project inventory, gain measurements, release and emergency stop rehearsals are carried forward from the [first report](owner-preview.md). The final supervisor and worker ran the exact five-rack replica with 39 intentions, actual RNNoise, ZamCompX2 and LoudMax, 15 input lanes and 14 observed outputs. The replica retains unity external filter and volume stand-ins. No physical levels or audible equivalence are inferred.

**Short check failed its all-cycle assertion.** [Output](owner-recovery/supervised.log) · [events](owner-recovery/studio-short.gz). All 1,835,008 output samples matched the independent reference, including four exact wet feeds. Maximum absolute error 1.20e−7 or less. One incomplete cycle occurred during inhibited routing setup. Link 166 became active 54.853 µs after driver 17 started the cycle. The incomplete notification followed at 21.332 ms and the recovered completion at 21.351 ms. The source's first callback was still 1.344 s away. The receiver and non-silent stimulus had not started. There was no eligible test audio to lose and no recorded worker gap or xrun. There was also no independent receiver observing that interval. This is a timing association. There is no proof of an upstream cause or of what unrelated desktop clients would have heard. The original assertion is unchanged. No rerun of that exercise or scheduling investigation.

**Ten-minute ordinary use passed.** [Replay](owner-recovery/long.log) · [driver and callback events](owner-recovery/soak.gz) · [resource measurements](owner-recovery/measure.log). The pinned candidate completed 28,125 consecutive 1,024-frame blocks at 48 kHz. All 432,000,000 generated input samples were checked. Zero of 403,200,000 output samples exceeded tolerance. The four wet mic outputs and direct Discord were exact. Largest absolute error was 2.98e−7 on recording/transcription. Maximum wet peak 0.91821. No clipping, invalid samples, reported xruns, incomplete cycles, driver deadline misses or worker progress gaps. Applied gain and mute ramps, application arrival and departure and GUI kills were included. Two additional [rendered GUI attachments](owner-recovery/reconnect.log) retained the same five worker PIDs and 72 link serials. No preview workers remained at teardown.

| Measurement | Result |
| --- | --- |
| Full driver duration p99 / max | 0.873 / 3.247 ms, at least 18.08 ms left |
| Source and receiver callback p99 / max | 40.74 / 479.35 µs and 5.16 / 506.40 µs |
| Peak reported worker render duration | Voice 2.000 ms, Line 1.831 ms, Master 0.187 ms, Chat mic 1.013 ms, Recording 0.772 ms. Worker p99 unavailable on this release build |
| Manager and five workers, 360 seconds | 5.14% of one core, 62.69 MiB summed RSS |
| CLI meter timestamp age, median / p99 / max | 40.64 / 69.99 / 70.90 ms across 100 polls. Three poll pairs repeated a counter |
| Speech timing, separate short-recording correlation | 3,008 samples, 62.67 ms including the driving monitor. No alignment adjustment to either oracle |

### Decision

Keep the candidate on hold. The original synchronous contract includes startup and has a stop rule for an unaccounted shared deadline failure. I continued with the separately requested ten-minute private exercise after the short check because the event was confined to inhibited staging before stimulus. Under the stricter all-cycle interpretation I should have stopped there for review. The resulting recording is independent ordinary-use evidence only. It cannot clear the failed check. No further fixture campaign, desktop trial or upstream investigation is proposed.

The remaining decision is whether to permit a **preview-only** distinction between a fully inhibited, physically isolated setup interval and active processing. In the former the owner could require closed consumers, physical mute, zero render authority and confirmed stable routes before any arm, with any observable anomaly aborting the trial. This would accept residual risk of a missed shared cycle during setup, including possible impact on other running clients. There is no reliable client-side guarantee of detecting it. All existing active audio, failure, privacy and rollback requirements would stand. Until explicitly reviewed, the strict startup requirement remains in force. Public acceptance and all previous failures remain unchanged.

### Recheck without live audio

[Regression log](owner-recovery/r-regression.log) covers 65 ordinary Rust tests, three serial allocation and native tests, Clippy and the service-only build. Formatting and local release/backup checks passed. [PCM hashes](owner-recovery/local.sha256) cover local private recordings. The first candidate's short and long recordings are under `target/owner/v1`. The synthetic recovery evidence in this report contains no desktop selectors. From the checkout with the local kit available, the following commands replay files only. The short score intentionally still exits nonzero on the incomplete-cycle assertion.

```sh
for case in r-clean r-invalid r-death r-stall; do
    python -B tests/owner/replay_fault.py "$case" || break
done
python -B tests/owner/recovery_regression.py
python -B tests/owner/long.py
python -B tests/owner/measure.py
python -B tests/owner/score.py supervised
```
