"""Offline checks of the recorded incident, independent of future runs."""

from bisect import bisect_left
import gzip
import json
from pathlib import Path
import tarfile

reports = Path("docs/reports")


def inspect(case, count):
    leads, installed = [], []
    results = []
    for i in range(count):
        with gzip.open(reports / f"D5-targets/{case}-{i:02}.json.gz") as f:
            m, server, rows, logs = json.load(f)
        assert all(0 < len(events) < 8192 for events in logs.values())
        starts = [t for k, d, t in server if k == "S" and d == m["driver"]]
        results.append(m["verdict"])
        # Third link is the rack's first output to line in all three cases.
        link, active = [(d, t) for k, d, t in server if k == "A"][2]
        _, u, v = m["links"][str(link)]
        n = bisect_left(starts, active)
        at = starts[n]
        leads.append(at - active)

        def first(unit, tag, source, since=0):
            return next(
                t
                for t, k, a, b, *_ in logs[unit]
                if k == tag and a == source and b == v and t >= since
            )

        sent = first("server.send", 30, u)
        received = first("r0.recv", 31, u)
        added = first("r0.node", 20, u)
        reset = first("server.node", 21, m["driver"])
        triggered = first("r0.node", 23, u, at)
        installed.append(active - added)
        assert (
            sent <= received <= added < active
            and reset < at <= triggered <= rows["line"][0]["ns"] < starts[n + 1]
        )
        assert rows["line"][0]["position"] == rows["generator"][n]["position"]
    print(
        case,
        results.count("passed"),
        "passed of",
        count,
        "min ACTIVE lead / target before ACTIVE (ns)",
        min(leads),
        min(installed),
    )
    if case != "wide":
        assert results == ["passed"] * count
        return
    assert results == ["blocked", "passed", "passed", "failed"]
    (incident,) = [t for k, d, t in server if k == "I"]
    assert starts[6] < incident < starts[7]
    assert m["links"]["242"][1:] == [140, 210]
    assert m["headers"]["line"][:2] == [4, 1]
    assert "incomplete driver cycle" in m["failures"]
    assert all(
        m["windows"][name]["wrong"] == 0 for name in ["generator", "witness", "mirror"]
    )
    events = sorted(
        e
        for unit in logs.values()
        for e in unit
        if starts[6] - 100000 < e[0] < starts[7] + 60000
    )
    for t, k, a, b, *rest in events:
        if b == 210 or (a, b) == (140, 14) or (k, b) == (22, 140):
            print(t - starts[6], k, a, b, *rest)
    before = [e for e in events if e[0] < incident]
    assert [e[2] for e in before if e[1] == 23 and e[3] == 210] == [14, 128, 136, 132]
    assert any(e[1:6] == [21, 14, 210, 5, 1] for e in before)
    assert any(e[1:7] == [25, 14, 210, 5, 1, 0] for e in before)
    assert (
        next(e[0] for e in before if e[1:4] == [23, 140, 14])
        < next(e[0] for e in before if e[1:4] == [20, 140, 210] and e[6] == 1)
        < next(t for k, d, t in server if k == "A" and d == 242)
    )
    assert not any(e[1] == 22 and e[3] == 210 for e in before)
    assert any(e[1:6] == [24, 140, 210, 5, 0] and e[7] == 1 for e in events)
    assert (
        rows["line"][4]["position"] == rows["generator"][7]["position"]
        and rows["line"][4]["status"]
    )


def historical():
    with tarfile.open(reports / "D5-steady/evidence.tar.xz") as archive:
        for name, lead in [("service-36-edits", 1563), ("child-3-sum", 1723)]:
            path = f"matrix-256-{name}/trace.json.gz"
            events, rows = json.load(gzip.GzipFile(fileobj=archive.extractfile(path)))
            starts = [t for k, d, t in events if k == "S"]
            active = [t for k, d, t in events if k == "A"][2]
            (miss,) = [t for k, d, t in events if k == "I"]
            assert starts[1] - active == lead and starts[1] < miss < starts[2]
            assert rows["generator"][1]["clock_ns"] < active
            assert rows["line"][0]["position"] == rows["generator"][2]["position"]
            print(
                name,
                "ACTIVE / incomplete relative to cycle 1 (ns)",
                -lead,
                miss - starts[1],
            )
        base = "matrix-256-child-60/"
        m = json.load(archive.extractfile(base + "result.json"))
        s, r = json.load(
            gzip.GzipFile(fileobj=archive.extractfile(base + "trace.json.gz"))
        )
    starts = [t for k, d, t in s if k == "S"]
    (incident,) = [t for k, d, t in s if k == "I"]
    assert starts[14] < incident < starts[15]
    for k, d, t in s:
        if d in (259, 260, 261) or k == "I":
            print(k, d, t - starts[14])
    for key, data in r.items():
        (row,) = [e for e in data if starts[14] <= e["ns"] < incident]
        assert not row["status"]
        print(key, row["ns"] - starts[14], row["finished"])
    assert m["starts"]["r6"][0] == 14 and m["starts"]["line"][9] == 15
    assert m["windows"]["line"]["wrong"] == 0
    # verify.c lane 9, first sample. Compare a hypothetical first render at 15.
    a = (15 * 256 * 2654435761 + 9 * 2246822519) & 0xFFFFFFFF
    full = -0.5 * (((a ^ (a >> 16)) & 65535) - 32768) / 262144
    assert abs(full - full / 240) > 1e-5
    print("predicted full / first ramp sample", full, full / 240)


if __name__ == "__main__":
    historical()
    inspect("mono", 16)
    inspect("sum", 16)
    inspect("wide", 4)
