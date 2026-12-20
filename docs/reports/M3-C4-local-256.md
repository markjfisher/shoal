# C4 review · Offline reconstruction of the local /256 failure

20 December 2026 · [Original report](M3-C4.md#separate-live-signal-verdict--failed) · [Unmodified capture](M3-C4/b/local-256.jsonl)

**Owner accepted the offline reconstruction. Continuity failed.** The first clock discontinuity remains unexplained. A latched safety stop on the six stereo racks accounts exactly for the subsequent receiver totals under the zero-output hypothesis. Those totals do not require millions of independent corruptions or replay of the preceding quantum. This analysis establishes no connection to PipeWire #5667 or the earlier transient churn case.

## What the capture records

The [test](../../tests/m3/signals.py#L10-L48) connected 15 channels in order through nine filters sharing one process. Nodes 2–4 carried zero-based channels 0–2 individually. Nodes 5–10 carried channels 3–14 in pairs. Each expected output was −0.5 times its channel's clock-indexed signal. All nodes reported first frame 26,700,256,616 at 48 kHz and 256 frames per block.

| Node | Measured callbacks | Clock gaps | Faulted callbacks |
| --- | ---: | ---: | ---: |
| Source 0 | 11,265 | 0 | 0 |
| Receiver 1 | 11,264 | 1 | 0 |
| Mono 2, 3, 4 | 11,265 / 11,265 / 11,266 | 0 each | 0 each |
| Stereo 5–10 | 11,265 each | 1 each | 6,518 each |

The receiver's first mismatch was frame 26,701,472,104. Its fault counter is distinct from its comparison errors. No missing buffers, callback deadline misses, link changes or xruns were reported. The record contains aggregates and limited markers, without the full sample planes, fault reasons or positions of all gaps.

## Why one discontinuity can silence the remainder

1. The [native adapter](../../tests/m3/host.c#L139-L160) compares the measured position to the preceding position plus duration. For a rack, a mismatch sets the block failure flag. The [statistics](../../tests/m3/host.c#L241-L272) increment gaps for a position mismatch and faults for each failed callback.
2. The [test bridge](../../tests/m3/bridge.rs#L106-L132) represents failure by setting input zero to `Input::Missing`. It passes `continuous = true`. With otherwise normal inputs this takes the renderer's missing-buffer branch, even when the original cause is timing. No actual missing plane is required.
3. [Renderer validation and silence](../../src/dsp/render.rs#L198-L260) latch the shared stop and zero writable outputs. Later callbacks encounter `SafetyStop` even if their clock positions are continuous. The [adapter](../../tests/m3/host.c#L193-L219) also zeros writable output on failure. No automatic dry path opens.

Thus 6,518 failed callbacks per stereo rack are consistent with one initiating fault followed by 6,517 stopped callbacks. Aggregate data cannot prove the first error type or exclude a coincident fault.

## Independent receiver calculation

The first mismatch is exactly 4,748 quanta after the common first frame. A reconstruction with **one skipped quantum** before the first bad block leaves 4,747 earlier callbacks. That leaves 11,264 − 4,747 = **6,517 receiver blocks** and 11,265 − 4,747 = **6,518 stereo rack blocks**. The same receiver endpoint follows independently from the gap-free source's measured length. The [measurement harness](../../tests/m3/lab.py#L145-L178) starts and ends process counters sequentially. Their final callbacks need not coincide. The exact gap location and size are inferred here. The gap counter alone gives neither.

The tested receiver interval is **26,701,472,104 through 26,703,140,455 inclusive**, or 1,668,352 frames. Across 12 channels there are 20,020,224 comparisons. Of these, 19,546 expected samples were already zero. The smallest nonzero expected magnitude is 1/8192, above the unchanged 0.00001 tolerance. The impulse gives peak error 0.5.

| Metric | Predicted for silence | Recorded |
| --- | ---: | ---: |
| Incorrect channel samples | 20,000,678 | 20,000,678 |
| Previous-block matches among errors | 19,547 | 19,547 |
| Peak absolute error | 0.5 | 0.5 |

The [receiver](../../tests/m3/host.c#L113-L138) checks previous-block equality **only on mismatches**. With silent output this counts a nonzero expectation now and a zero expectation 256 frames earlier. The shifted window has different boundaries. No zero pairs overlapped at this offset. These matches are fully explained by expected zeros. Extending the receiver hypothesis by one additional quantum instead predicts 20,003,748 errors.

## Reproduce without PipeWire

Run from the repository root with Python 3. The integer numerator below independently implements [signal_at](../../tests/m3/host.c#L65-L70), including unsigned wraparound and the marker override. The SHA-256 identifies the scored artifact. Only the JSON file is read.

```python
from pathlib import Path
import hashlib, json

data = Path("docs/reports/M3-C4/b/local-256.jsonl").read_bytes()
assert hashlib.sha256(data).hexdigest() == "7b1213cc3efdec81d031bd2fab89aa7e66444cb141ffbec79b135168eb8f154c"
src, rx, *_ = json.loads(data)["nodes"]
start, end, n = rx["first_bad"], src["first"] + src["samples"], rx["n"]

def numerator(k, ch):
    if k % 4096 == 0:
        return 4096
    h = (k * 2654435761 + ch * 2246822519) & 0xffffffff
    return ((h ^ (h >> 16)) & 1023) - 512

bad = previous = 0
for ch in range(3, 15):
    zeros = {k for k in range(start - n, end) if numerator(k, ch) == 0}
    bad += end - start - sum(k >= start for k in zeros)
    previous += sum(k + n < end and k + n not in zeros for k in zeros)
print(start, end - 1, bad, previous)
assert (bad, previous) == (rx["bad"], rx["previous_block_matches"])
```

The aggregate fit is exact. The capture cannot prove silence sample by sample. The cause of the gap, relative callback scheduling and any other simultaneous faults remain unknown. Keep the original failed assertion, unrun cases and all outstanding live gates. No live rerun or upstream investigation formed part of this review.
