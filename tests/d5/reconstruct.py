"""Offline only. Enumerate compatible single-block omissions, no PCM inference."""

import json
from pathlib import Path

src, rx, *racks = json.loads(Path("docs/reports/M3-D5/b/local-256.jsonl").read_bytes())[
    "nodes"
]
n, first, end = rx["n"], rx["first"], src["blocks"]
assert all(a["first"] == first and a["n"] == n for a in [src, rx, *racks])
assert src["gaps"] == 0 and end - rx["blocks"] == rx["gaps"] == 4
assert (rx["first_bad"] - first) == 2748 * n
# One block missed on first rack gap. Assume RX misses the same three,
# plus one unknown block after the last group starts.
groups = {}
ch = 0
for r in racks:
    width = 1 if r["id"] < 5 else 2
    if r["faults"]:
        start = r["blocks"] - r["faults"] + 1
        groups.setdefault(start, []).extend(range(ch, ch + width))
    ch += width
print(groups)
skips = {k - 1 for k in groups}
assert skips == {2747, 3122, 3134}


def zero(k, c):
    if k % 4096 == 0:
        return False
    h = (k * 2654435761 + c * 2246822519) & 0xFFFFFFFF
    return ((h ^ (h >> 16)) & 1023) == 512


bad, prev = [0] * end, [0] * end
for start, channels in groups.items():
    for ch in channels:
        for j in range(start, end):
            bad[j] += n
        for k in range(first + (start - 1) * n, first + end * n):
            if zero(k, ch):
                j = (k - first) // n
                if j >= start:
                    bad[j] -= 1
                if j + 1 < end and not zero(k + n, ch):
                    prev[j + 1] += 1
a, b = (sum(v) - sum(v[j] for j in skips) for v in [bad, prev])
print("Before fourth omission", a, b)
candidates = [
    j
    for j in range(max(groups) + 1, end)
    if (a - bad[j], b - prev[j]) == (rx["bad"], rx["previous_block_matches"])
]
print("Compatible fourth omissions", len(candidates), candidates[:10])
if candidates:
    j = candidates[0]
    print("Example", sorted(skips | {j}), a - bad[j], b - prev[j])

assert candidates and rx["error"] == 0.5
assert any(not zero(rx["first_bad"], c) for c in groups[min(groups)])
omitted = skips | {candidates[0]}
comparisons = sum(
    (end - start - sum(j >= start for j in omitted)) * len(channels) * n
    for start, channels in groups.items()
)
print("Comparisons", comparisons, "expected zeros", comparisons - rx["bad"])
print(
    "A whole previous quantum at every mismatch would require",
    rx["bad"],
    "previous matches, observed",
    rx["previous_block_matches"],
)
