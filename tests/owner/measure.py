"""Offline summaries. The explanatory lag estimate never selects an oracle offset."""

from score import out, json, gzip, samples, subprocess
from bisect import bisect_right

f = out / "supervised"
m = json.load(gzip.open(f / "events.gz"))
b = int((f / "start").read_text())
at = m["source-trace"][b][2]
with subprocess.Popen([out / "lag"], stdin=subprocess.PIPE) as p:
    for name, n in [("source", 15), ("receiver", 14)]:
        a = samples(f, name)
        offset = (at - m[name + "-trace"][0][2]) // 1024
        for k in range(offset, offset + 128):
            p.stdin.write(a[k * n * 1024 : k * n * 1024 + 1024])
    p.stdin.close()
    assert p.wait() == 0


def values(a):
    s = sorted(a)
    return [round(s[int(x * (len(a) - 1))], 4) for x in (0, 0.5, 0.99, 1)]


rows = [json.loads(line) for line in (out / "meters.log").read_text().splitlines()]
print("observed ages ms min median p99 max", values([w[2] for r in rows for w in r]))
print(
    "consecutive polls with at least one repeated counter",
    sum(
        any(i[1] == j[1] for i, j in zip(a, b, strict=True))
        for a, b in zip(rows, rows[1:])
    ),
)
rows = [json.loads(line) for line in (out / "resources.log").read_text().splitlines()]
print("cpu", rows[-1]["seconds"], sum(v[0] for v in rows[-1]["processes"].values()))
print(
    "RSS MiB",
    values([sum(v[1] for v in r["processes"].values()) / 1048576 for r in rows]),
)
for name in ["control", "supervised", "soak"]:
    m = json.load(gzip.open(out / name / "events.gz"))
    driver = m["nodes"]["capture"]
    starts = [int(t) for k, i, t in m["server"] if k == "S" and i == driver]
    done = [int(t) for k, i, t in m["server"] if k == "C" and i == driver]
    d = [(done[bisect_right(done, t)] - t) / 1e6 for t in starts[:-1]]
    print(name, "driver full graph ms", values(d))
    for w in m["workers"]:
        a = w["native"]
        print(
            w["name"],
            "peak render ns",
            a["peak_render_ns"],
            "age at last receiver ms",
            (m["receiver-trace"][-1][0] - a["progress"]["last"]["nsec"]) / 1e6,
        )
