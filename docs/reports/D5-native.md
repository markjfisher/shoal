# D5 · Native processing through driver changes

21 December 2026 · [Approved contract](../milestones/D5-native-contract.md) · [Previous investigation](D5-investigation.md)

**Worker behaviour demonstrated. Live acceptance failed.** In all four hot fan-outs the same worker processed through both driver changes. Its captured input and rendered output agreed with the independent references throughout. Yet one microphone branch delivered the previous quantum, and at /256 two existing receivers each missed a block. Keeping the rack running solves the clock-triggered quarantine in these cases. It cannot prove continuous delivery.

## What changed

- [Native adapter](../../src/service/worker/diagnostic.h) and [renderer](../../src/ladspa/native.rs) process each valid 48 kHz block of 1–2,048 frames once. Both absolute-position vetoes are gone. [Timing observations](../../src/ladspa/native/timing.rs) retain the first incident's old and new coordinates, interval, counters and latest cycle. Clock ID, DISCONT, XRUN_RECOVER, leaving streaming and same-clock jumps can change timing confidence without changing DSP state. The previous duration sets the next comparable position.
- Each generation counts successful render frames from zero. Control application uses that local block start. Existing ramps, compatible processor instances, plan swaps and control-side reclamation continue across handoffs. PipeWire still schedules the work. No added audio queue, timer, catch-up, forced driver, discarded prefix or delay compensation.
- Successful return of the output buffers publishes a completed snapshot with the queued plane mask. A bounded 128-entry queue carries **metadata only**. Overflow is counted without stalling processing. [Private feedback v2](../../src/service/manager/muted/diagnostic.rs) checks generation, monotonic progress, coherent application coordinates and rate, and withholds stale feedback. Only the independent receiver establishes delivery.
- Invalid formats, malformed buffers, missing required planes, queue errors and real processing failures retain fault containment. A timing event cannot clear a latch, change routing or ownership, reset a worker, grant playback or expose dry audio. Normal activation remains safety-muted. The private diagnostic grant, per-rack process and watchdogs remain required.

## Private signal evidence

One fresh isolated fixture per row, sequentially, no retries. Only the explicit private server and disposable roots were used. No desktop audio, hardware, upstream checks or scheduler changes. At 48 kHz each source owed 144,384 frames (3.008 s). Source and rack start at block zero. The direct processed receiver and a separate transparent source witness became eligible at block one. Both stayed connected. Hot cases added the FL inputs and monitor receivers of `mic_sink` and `discord_mic_sink` after at least 24,000 rendered frames and removed them in reverse order after at least 96,000. The three original link serials survived at checkpoints.

The gain case used −0.5. Mixed processing used two LADSPA Mono Amplifiers (2 and 1.5), LV2 RNNoise and a nested return at 0.75. The independent C reference ran from the original input including pre-attachment history. Both references include the 240-frame startup ramp. Exact source and transparent checks and the existing wet absolute tolerance of 0.00001 applied at zero added delay.

| Quantum and chain | Direct-only result, frames per receiver | Hot fan-out, direct and witness each | Mic errors / received | Discord errors / received |
|---|---:|---|---:|---:|
| 1,024 gain | Pass · 143,360 | 143,360 exact | 69,560 / 69,632 | 0 / 68,608 |
| 1,024 mixed | Pass · 143,360 | 143,360 exact | 58,404 / 68,608 | 0 / 68,608 |
| 256 gain | Pass · 144,128 | 143,872 · missing block 107 | 71,319 / 71,424 | 0 / 70,912 |
| 256 mixed | Pass · 144,128 | 143,872 · missing block 106 | 57,234 / 71,680 | 0 / 71,168 |

**Processing and recovery.** All eight generator and rack input captures were exact. Maximum rack output error was 5.83 × 10⁻¹¹ or less for gain and zero for mixed. In each fan-out the worker stayed bound across 14 → 74 → 14 without DISCONT, quarantine, late render or lost progress reports. Removal returned processing to the original driver. No raw fallback was observed.

**Delivery failure.** After its first block, every mic sample in all four captures exactly equalled the preceding rack output block. That is 21.333 ms at /1,024 or 5.333 ms at /256. The first block was zero in three cases and already matched the previous output in /256 mixed. This comparison is diagnostic only. The Discord observations matched the current reference. The first measured discrepancy lies between the rack output and the mic monitor receiver. These taps cannot locate it inside the sink, forwarding path or receiver, establish advertised latency, or attribute it to #5667.

**Loss on existing routes.** At /256 the missing zero-based source block in each row was the first on clock 74. The rack received and rendered it. Both the direct receiver and the witness bypassing the entire rack missed it. Link pause and reactivation events occurred without replacement. The initial scorer treated a pause as an end and reactivation as a fresh start. Its original scores are retained. Offline replay now holds every surviving link responsible from first activation until actual removal. All later comparisons remain unshifted. The resulting mismatch totals include displacement after loss and do not count independent corruptions.

**Timing still unproved.** Source clock timestamp steps entering and leaving driver 74 were 15.538 / 35.775 ms, 13.508 / 29.263 ms, 10.270 / 9.855 ms and 15.772 / 9.562 ms in table order. Intervening starts and long intervals prevent proof of continuous scheduling. Some /256 activation times also fell outside their command windows. Driver incomplete notifications occurred in /1,024 gain and /256 mixed fan-out, with a failed source driver deadline check in the latter. Server xrun counters showed no increase. None of these observations alone establishes how many samples were lost. Ambiguous boundaries block a pass even when PCM agrees. Known failures take precedence.

## Independent verification

[Source and oracle](../../tests/d5/identity.py) use source ordinal, channel, numbered markers every 256 samples, deterministic variation and synthetic speech. The [probe](../../tests/d5/probe.c) advances attempted ranges even on publication failure. The original clock-indexed mode retains its strict check. The [fixture observer](../../tests/d5/driver.h) records up to 16,384 driver and link events. Each private trace holds up to 1,024 callbacks. The worker's pre-touched 16 MiB diagnostic capture records its first input and output planes. These copies never feed playback.

[Scoring](../../tests/d5/contract.py) establishes obligations from topology events and source cycles before comparing PCM. It checks clock and cycle agreement, driver completion, same-driver progression, eligible spans, sample counts and samples independently. A common pause cannot pass solely because every stream resumes at the same ordinal. The replay also checks required traces, activation against driver starts and gaps larger than one nominal clock period rounded up to nanoseconds. This is a conservative evidence check only. It does not drive audio.

[Deliberate injections](D5-native/injections.log) rebased timestamps at the corruption. Valid handoff passed. Drop, duplicate, stale block, swapped channel, one-sample displacement, previous quantum and nonfinite data all failed. A scheduled cycle omitted everywhere failed. An unprovable common pause and saturated trace each blocked acceptance.

### Measurements

| Case | Completed cycles | Driver p50 / p95 / p99 / max µs | Peak render µs | Rack CPU % | RSS KiB |
|---|---:|---|---:|---:|---:|
| 1,024 gain direct | 141 | 56 / 68 / 77 / 83 | 22 | < resolution | 22,716 |
| 1,024 gain fan-out | 141 | 62 / 89 / 109 / 111 | 42 | < resolution | 22,708 |
| 1,024 mixed direct | 141 | 635 / 820 / 968 / 1,158 | 1,114 | 3.26 | 32,996 |
| 1,024 mixed fan-out | 141 | 684 / 857 / 994 / 1,063 | 1,008 | 3.26 | 32,332 |
| 256 gain direct | 564 | 30 / 43 / 62 / 105 | 47 | 0.33 | 22,932 |
| 256 gain fan-out | 564 | 32 / 49 / 58 / 80 | 21 | 0.33 | 22,548 |
| 256 mixed direct | 564 | 556 / 710 / 780 / 1,028 | 978 | 9.82 | 32,960 |
| 256 mixed fan-out | 563 | 575 / 928 / 1,274 / 1,746 | 1,695 | 10.76 | 32,932 |

Driver times span server start to completion for completed source cycles only. Peak Rust render excludes adapter work. CPU estimates use 100 Hz process ticks relative to one core. End RSS includes tracing. Main process scheduling policy was 0, with no inference about data threads. Linux one-minute load was 0.66–0.96 on 24 logical CPUs, without injected load or a confirmed quiet interval. These short observations cannot establish soak performance.

## Regression evidence and limits

- [Release tests](D5-native/final-unit.log) passed 5/5. Four historical clock traces replayed as metadata, preserving original status 24. Independent PCM provided the audio tests. Both required quanta matched 258,048 samples each with 100 edits each. Missing required masks still refused advancement. The Rust allocation audit covered 1,260 mixed blocks plus the existing 1,200 audited blocks. Foreign library allocations remain outside that audit.
- Two real RNNoise graphs matched exactly across 161,200 frames in 320 irregular blocks each, including a driver switch during a ramp, flags, position jumps and wake. Both applied at local frame 8,060. Compatible instances survived. Forcing 41 metadata drops preserved the audio and subsequent progress.
- [D4](D5-native/d4_signal.log) retained 6,531 silent blocks after an injected processing discontinuity and required explicit generation recovery. [M5 faults](D5-native/faults.log), [M6 history](D5-native/history.log) (153,600 retained samples) and [M0](D5-native/check.log) passed. [No-link supervision](D5-native/idle.log) quarantined SIGKILL in 4.3 ms and SIGSTOP in 596.4 ms and refused wrong or absent grants. [Idle GUI](D5-native/idle_gui.log) produced zero edits and samples at both resolutions.
- [All-feature Rust tests](D5-native/rust.log) passed 63 with three opt-in tests ignored and exercised separately in release. Formatting and [strict Clippy](D5-native/lint.log) passed.
- The eight captures precede final feedback rate, overflow and stale-record checks, fixture listener ID lifetime hardening and per-attempt probe mask clearing on failed queue return. Final changes received offline, compile or no-link coverage only. No publication error occurred in these captures. The stricter replay preserved every verdict. No failed signal exercise was repeated.

### Reproduce without audio

From the repository root with Python 3.12+ and assertions enabled, run these offline checks.

```sh
python -B tests/d5/identity.py
python -B tests/d5/replay.py
```

A successful replay means the [recorded failures and passes](D5-native/replay.log) match [the full scorecards](D5-native/results.json). The [archive](D5-native/captures.tar.xz) contains PCM, synthetic source material, reference output, event traces and original scores. SHA-256 is `400cb9289e3fa23fb0fba3ceb321303bc6835b425f8b13d5df048bb42e34976e`. Replay requires neither plugins nor PipeWire.

## Review boundary

**Final D5 remains failed.** Preserve [all earlier results](M3-D5.md), including the old Voice quarantines, #5667, 3,584 churn and 512 termination errors and the unexplained initiating gaps preceding 20,000,678 and 29,316,882 errors. No common cause is established. Full B–D and D5 criteria remain unchanged, including 15-channel coverage, zero unexplained delay and skew, shared-driver isolation, callback stalls, GUI churn, soak and owner trials. Those gates were held after the signal failures.

The next decision is whether to authorise a bounded private comparison of the two sink paths at their input and monitor boundaries, including declared latency and the pause events on existing links. Keep the unshifted oracle. No production or hardware trial is recommended.
