"""Offline reconstruction of the failed restart only. No acceptance override."""

from score import out, samples, gzip, json
from bisect import bisect_right

folder = out / "invalid"
m = json.load(gzip.open(folder / "events.gz"))
src = samples(folder, "source")
rows = m["source-trace"]
b = m["b"]
n = 1024
driver = rows[b][6]
starts = [int(t) for k, i, t in m["server"] if k == "S" and i == driver]
completions = [int(t) for k, i, t in m["server"] if k == "C" and i == driver]
# AUX1 from the driving capture adapter is exactly one cycle old.
at = bisect_right(starts, rows[b + 24][0])
origin = starts[at]


def ms(t):
    return round((int(t) - origin) * 1e-6, 3)


print("driver", driver, "injection cycle", origin)
print("marker", list(src[((b + 24) * 3 + 1) * n : ((b + 24) * 3 + 1) * n + 2]))
for key in ["detected", "restart"]:
    print(key, ms(m[key]))
for k, i, t in m["server"]:
    if k in "LARP" and int(t) >= origin:
        print(k, i, ms(t))
end = bisect_right(
    starts, int(next(t for k, i, t in m["server"] if k == "R" and i == 141))
)
print(
    "driver obligations through peer removal",
    end - at,
    "misses",
    sum(
        completions[bisect_right(completions, starts[i])]
        >= min(starts[i + 1], starts[i] + 1e9 * n / 48000)
        for i in range(at, end)
    ),
)
print("journal filled, last record ms", ms(m["edges"][-1][0]))
for key, lane, gain in [("healthy", 2, 0.5), ("target", 1, -0.5)]:
    data = samples(folder, key)
    checked = errors = 0
    for i, row in enumerate(m[key + "-trace"]):
        if row[6] != driver or row[10]:
            print(key, "first rejected cycle ms", ms(row[0]), "driver", row[6])
            break
        j = (row[2] - rows[b][2]) // n
        if j < 0:
            assert not any(data[i * n : (i + 1) * n])
            continue
        off = ((b + j - 1) * 3 + lane) * n
        expected = [0] * n if key == "target" and j >= 25 else src[off : off + n]
        actual = data[i * n : (i + 1) * n]
        if j >= 25:
            print(key, "block", j, ms(row[0]), max(map(abs, actual)))
        errors += sum(
            not abs(a - gain * x) <= 1e-5 for a, x in zip(actual, expected, strict=True)
        )
        checked += 1
    print(key, checked, "pre-transition blocks, wrong samples", errors)
print("FAILED. No post-transition continuity claim.")
