# Owner preview · Voice level correction · 21 December 2026

**Desktop trial paused at the Carla baseline.** [Handover sheet](../owner-preview.md) · [Revised pin](owner-voice/release.txt) · [Previous qualification](owner-recovery.md)

## What changed

The owner confirmed Analogue 1 → Mix E (+3.5 dB) → PCM 1 → AUX0. Keep the interface, external volumes and mic position fixed for comparison. The speech-only Carla measurement gave the following levels at 48 kHz / 1,024. These are simultaneous pre-encode measurements. The MP3s alone cannot establish the gain.

| Path | Peak dBFS | RMS dBFS |
| --- | ---: | ---: |
| AUX0 | −27.093 | −44.499 |
| Each wet virtual mic | −3.564 | −21.885 |

Effective speech gain was **22.614 dB RMS**. Peak correlation was at 3,008 samples (62.67 ms), including the observation path. This is a baseline for repeating the same local test, not a call latency measurement. Desktop ERR advanced from 45 to 46 between snapshots, with no audible dropout reported. It stayed at 46 during monitoring. Refresh before handover. Keep the hashed local baseline under `target/owner/baseline-20261221T141000Z`.

The separate profile uses Mono Amplifier ×3.981 (+12 dB), RNNoise Mono (80%, 302 ms, 0 ms), then LoudMax Mono (threshold −13 dB, output −3 dB, intersample detection on). This gives another 10 dB below limiting. Both wet feeds share the result. The mixer trims remain unity. Positive gain stays inside the reviewed plugin chain, preserving the supervisor's gain restrictions. The previous unity kit is intact. No changes to the other four racks, 39 routes, worker executable or authority checks.

## Level and overload checks

[Independent offline sweep](owner-voice/calibrate.log) uses synthetic speech scaled to the measured peak. At −27.093 dBFS input peak it delivered −4.788 peak and −24.729 RMS from −46.657 RMS input. Effective gain was 21.928 dB, 0.686 dB below the observed Carla gain. On identical synthetic speech the saved Carla gain model was 1.279 dB louder than the candidate. That model applies the saved linear amplification and host volumes around a separate RNNoise instance. It does not predict analogue distortion or listener preference. At input peaks of −21, −12 and 0 dBFS, the highest output sample was −3.008 dBFS. Cold silence remained zero. LoudMax reports 66 samples (1.375 ms) at 48 kHz. A limiter cannot repair clipping upstream.

## Private verification

[Short comparison](owner-voice/score.log) passed all 14 return channels with no incomplete driver cycles. The independent LADSPA host applies the same three processors, preserving the established monitor-age rules. No alignment search enters scoring. [Two GUI terminations](owner-voice/reconnect.log) preserved all five worker identities and 72 link serials with advancing counters.

[Ten minutes](owner-voice/long.log) passed with 0 wrong of 403,200,000 samples across 28,125 cycles, no completion misses, xruns or worker faults. The four wet channels matched exactly and peaked at 0.70648. [Measurements](owner-voice/measure.log) show 3,074 samples (64.042 ms) to the private wet receiver, consistent with the extra 66 frames. Whole graph p99 / max 0.796 / 2.915 ms against 21.333 ms, Voice max 1.636 ms. Six processes averaged 4.96% of one core over 360 s, summed RSS 62.94 MiB. Across 100 polls the maximum meter age was 74.92 ms. Five adjacent pairs repeated at least one counter. The end-of-recording snapshot age includes capture tail time. The unchanged transport control is reused.

The changed chain passes private qualification. Reuse previous fault, recovery and rollback evidence for unchanged components. The historical inhibited startup failure and public D5 failures stand. The owner accepted shared scheduling risk only during fully inhibited setup with independent physical mute, consumers closed, zero authority and routing verified stable before arm. No new desktop activation. Confirm the new pin first. Check level, noise suppression, listening quality and delay on real speech before accepting the change. End the trial with verified rollback.

Offline replay with the local kit and [capture hashes](owner-voice/local.sha256) from the checkout root

```sh
(cd target/owner/voice && sha256sum -c ../../../docs/reports/owner-voice/local.sha256)
target/owner/voice/calibrate /usr/lib/ladspa/amp.so "$HOME/audio/plugins/ladspa/librnnoise_ladspa.so" /usr/lib/ladspa/la_LoudMax64.so <target/d5/input.f32
SHOAL_OWNER_VOICE=1 python -B tests/owner/score.py supervised
SHOAL_OWNER_VOICE=1 python -B tests/owner/long.py
SHOAL_OWNER_VOICE=1 python -B tests/owner/measure.py
```
