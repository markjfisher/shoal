"""Check each independent cycle, never rebase on PCM. A gap is not proof of silence."""

from score import out, samples, sys, json, gzip
from bisect import bisect_right
from collections import Counter


def score_fault(folder):
    m = json.load(gzip.open(folder / "events.gz"))
    b = m["b"]
    n = 1024
    src = samples(folder, "source")
    trace = m["source-trace"]
    position = trace[b][2]
    driver = trace[b][6]
    starts = [int(t) for e, i, t in m["server"] if e == "S" and i == driver]
    base = bisect_right(starts, trace[b][0]) - 1
    incomplete = [int(t) for e, i, t in m["server"] if e == "I" and i == driver]
    done = [int(t) for e, i, t in m["server"] if e == "C" and i == driver]
    print(
        "driver",
        driver,
        "cycles",
        len(starts),
        "incomplete",
        len(incomplete),
        "xruns",
        {k: v for k, v in m["xruns"].items() if v},
        "journal",
        len(m["edges"]),
    )
    print(
        "outstanding",
        Counter(tuple(row[3:7]) for row in m["edges"] if row[1] == 25 and row[5]),
    )
    assert len(m["edges"]) < 8192
    end = min(len(trace) - b, len(starts) - base - 1)
    bad = []
    for k in range(end):
        x = trace[b + k]
        a, z = starts[base + k : base + k + 2]
        j = bisect_right(done, a)
        if j >= len(done) or done[j] >= z or done[j] - a >= n * 1e9 / 48000:
            bad.append(k)
        assert (
            x[2] == position + k * n
            and x[6] == driver
            and a <= x[0] < z
            and x[5] & 6 == 6
        )
    print("misses", bad)
    if m["kind"] and "detected" in m:
        print("quarantine upper bound ms", (m["detected"] - starts[base + 25]) / 1e6)
    for lane, k in [(2, "healthy"), (1, "target")]:
        data = samples(folder, k)
        rows = m[k + "-trace"]
        counts = Counter()
        missing = []
        errors = 0
        runs = []
        for i, row in enumerate(rows):
            j = (row[2] - position) // n
            if j >= end:
                break
            if j < 0:
                assert not any(data[i * n : (i + 1) * n])
                continue
            if j != sum(counts.values()):
                missing.append(j)
            assert (
                row[6] == driver
                and starts[base + j] <= row[0] < starts[base + j + 1]
                and row[11] * 48000 < n * 10**9
            )
            off = ((b + j - 1) * 3 + lane) * n
            want = src[off : off + n] if j else [0] * n
            received = data[i * n : (i + 1) * n]
            if lane == 1 and m["kind"] and j >= 25:
                if row[0] < m.get("rearm", float("inf")):
                    want = [0] * n
                elif "new" in m:
                    w = m["new"]["muted_workers"][0]["native"]
                    at = w["first"] + w["applied_at"]
                    want = [
                        x * max(0, min(1, (row[2] + t - at + 1) / 240))
                        for t, x in enumerate(want)
                    ]
            errors += sum(
                not abs(a - (0.5 if lane == 2 else -0.5) * x) <= 1e-5
                for a, x in zip(received, want, strict=True)
            )
            role = "audio" if any(received) else "silent"
            counts[role] += 1
            if not runs or runs[-1][1] != role:
                runs.append((j, role))
        print(
            k,
            "errors",
            errors,
            "blocks",
            sum(counts.values()),
            "of",
            end,
            "transitions",
            runs,
            "header",
            m[k],
        )
        if k == "healthy":
            assert (
                not missing
                and not errors
                and sum(counts.values()) == end
                and not m[k][1]
            )
            old = m["before"]["muted_workers"][1]
            new = m["status"]["muted_workers"][1]
            assert old["pid"] == new["pid"] and not new["native"]["late"]
            assert (
                m["before"]["routes"][2:4][0]["links"]
                == m["status"]["routes"][2:4][0]["links"]
            )
        else:
            assert not errors
    if not m["kind"]:
        assert not bad and not incomplete
    assert "after" in m


if __name__ == "__main__":
    score_fault(out / sys.argv[1])
