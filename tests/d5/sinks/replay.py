"""Verify the fixed, unshifted obligations, then diagnose cycle age separately."""

from array import array
from bisect import bisect_right
from itertools import groupby
from pathlib import Path
from tempfile import TemporaryDirectory
import json, struct, sys, tarfile, zlib

sys.path.insert(0, "tests/d5")
from identity import FRAMES, Score, signal

root = Path("docs/reports/D5-sinks")
archive = root / "captures.tar.xz"


def tick(r):
    return (r["driver"], r["clock_ns"], r["position"])


def assess(folder):
    m = json.loads((folder / "trace.json").read_text())
    n = m["quantum"]
    length = FRAMES // n
    events = m["server"]
    rows = m["traces"]
    src = rows["generator"]
    s = Score()
    pcm = signal(m["seed"], 0, FRAMES)

    def data(key):
        return array("f", zlib.decompress((folder / key).read_bytes()))

    assert len(src) > length
    s.drivers(src[:length], events, n)
    for key, stream in rows.items():
        s.events(key, stream, n)
        if key != "rack":
            _, status, peak = m["headers"][key]
            s.check(
                not status and peak * 48000 < n * 10**9, key + " probe failed or late"
            )
        s.check(
            all(r["outputs" if key == "generator" else "inputs"] == 1 for r in stream),
            key + " plane",
        )
    s.check(
        all(v == m["xruns_before"].get(k, 0) for k, v in m["xruns_after"].items()),
        "xrun",
    )
    s.pcm("generator", data("generator")[:FRAMES], pcm)
    expected = pcm[:]
    if m["worker"]:
        if s.windows["generator"]["bad"]:
            # Independently identify the legacy source. Never substitute this
            # for the requested reference or change a failed verdict.
            def legacy(at):
                h = (at * 2654435761) & 0xFFFFFFFF
                return (
                    1.0 if at % 4096 == 0 else (((h ^ (h >> 16)) & 1023) - 512) / 4096
                )

            assert data("generator")[:FRAMES] == array(
                "f", (legacy(r["position"] + i) for r in src[:length] for i in range(n))
            )
            s.require(False, "legacy generator, scheduling evidence only")
        v = m["final"]["native"]
        s.check(not m["final"]["fault"] and not v["late"], "worker fault or late")
        s.require(
            not v["metadata_lost"] and not v["progress"]["drops"], "feedback overflow"
        )
        s.edge(
            "input",
            src,
            rows["rack"][:length],
            data("input")[:FRAMES],
            pcm,
            0,
            length,
            n,
        )
        for i in range(FRAMES):
            expected[i] *= -0.5 * min(1, (i + 1) / 240)
        s.pcm("output", data("output")[:FRAMES], expected, 1e-5)

    # Match links to the actual command sequence, never to sample values.
    added = [i for kind, i, _ in events if kind == "L"]
    commands = [cmd for cmd in m["links"] if cmd[2] != "-d"]
    assert len(set(added)) == len(commands) == len(added)
    edges = {}

    def links(snap):
        return {
            o["id"]: o["info"]["props"]["object.serial"]
            for o in snap
            if o["type"].endswith(":Link")
        }

    original = links(m["snapshots"][0])
    s.check(
        all(original.items() <= links(snap).items() for snap in m["snapshots"]),
        "changed link serial",
    )
    for oid, (begin, finish, _, dest) in zip(added, commands, strict=True):
        active = [t for k, i, t in events if k == "A" and i == oid]
        off = next((t for k, i, t in events if k == "R" and i == oid), None)
        s.require(len(active) == 1, "reactivation")
        s.require(begin <= active[0] <= finish, "ambiguous activation")
        if dest.endswith(":lane-0"):
            edges[dest.split(":")[0]] = (active[0], off)
    assert set(edges) == set(rows) - {"generator", "rack"}
    obligations = {}
    stamps = {tick(r): i for i, r in enumerate(src[:length])}
    diagnostics = {}
    for key, (on, off) in edges.items():

        def boundary(t):
            if t is None:
                return length
            j = sum(r["ns"] < t for r in src[:length])
            if j < length:
                s.require(
                    any(
                        k == "S" and d == src[j]["driver"] and t <= a <= src[j]["ns"]
                        for k, d, a in events
                    ),
                    key + " mid-cycle boundary",
                )
            return j

        start, end = boundary(on), boundary(off)
        obligations[key] = [start, end]
        s.check(
            bool(off) == (key in m["order"] and m["case"] != "minimal"),
            key + " lifetime",
        )
        stream = [r for r in rows[key] if r["ns"] < src[length]["ns"]]
        actual = data(key)[: len(stream) * n]
        wet = m["worker"] and key != "witness"
        if key == "direct" and wet:
            s.check(
                all(r["outputs"] == 1 for r in rows["rack"][start:end]),
                "missing output",
            )
        s.edge(
            key,
            src[:length],
            stream,
            actual,
            expected if wet else pcm,
            start,
            end,
            n,
            1e-5 if wet else 0,
        )
        # Diagnostics only. After loss the score above never realigns.
        reference = data("output" if wet else "generator")
        indices = [stamps.get(tick(r)) for r in stream]
        age = []
        for j, i in enumerate(indices):
            block = actual[j * n : (j + 1) * n]
            label = "unmatched"
            if i is not None:
                if block == reference[i * n : (i + 1) * n]:
                    label = "current"
                elif i and block == reference[(i - 1) * n : i * n]:
                    label = "previous"
                elif not any(block):
                    label = "zero"
            age.append((stream[j]["driver"], label))
        diagnostics[key] = dict(
            missing=sorted(set(range(start, end)) - set(indices)),
            segments=[[d, label, len(list(g))] for (d, label), g in groupby(age)],
        )

    names = {}
    latencies = {}
    for snap in m["snapshots"]:
        for o in snap:
            info = o["info"]
            props = info["props"]
            if "node.name" in props:
                names[o["id"]] = props["node.name"]
            assert not any(
                props.get(k) for k in ("link.async", "link.feedback", "node.async")
            )
            if props.get("port.name") in ("input_FL", "capture_FL"):
                lat = info["params"]["Latency"]
                if lat:
                    assert all(
                        v == 0 for l in lat for k, v in l.items() if k != "direction"
                    )
                    latencies[str(o["id"])] = sorted(l["direction"] for l in lat)
    details = dict(
        obligations=obligations, receivers=diagnostics, latency_directions=latencies
    )
    # Locate reactivation relative to the first scheduled cycle, including
    # cases in which no corresponding receiver callback exists.
    if n == 256:
        first = next(i for i, r in enumerate(src) if r["driver"] == 74)
        zero = src[first]["ns"]
        details["transition"] = dict(
            block=first,
            callbacks_us={
                key: round(
                    (next(r["ns"] for r in seq if r["driver"] == 74) - zero) / 1000, 1
                )
                for key, seq in rows.items()
                if key not in ("m", "d")
            },
            events_us=[
                [kind, i, round((t - zero) / 1000, 1)]
                for kind, i, t in events
                if -20_000_000 < t - zero < 1_000_000
                and (kind in ("A", "P") or i == 74)
            ],
        )
    if "journal" in m:
        log = m["journal"]
        assert all(len(seq) < 8192 for seq in log.values())
        schedule = log["schedule"]
        details["policy"] = [r[1:] for r in log["policy"]]
        start = next(r for r in schedule if r[1] == 6 and r[2] in (74, 79))
        before = [r for r in schedule if r[0] < start[0] and r[1] in (5, 6)]
        details["first_sink_targets"] = [r[3] for r in reversed(before) if r[1] == 5][
            : start[4]
        ]
        # Match converter calls nested inside server node processing.
        calls = [r for r in schedule if r[1] in (3, 4)]
        times = [r[0] for r in calls]
        cycles = {(r["driver"], r["position"]): j for j, r in enumerate(src)}
        origin = data("output" if m["worker"] else "generator")
        observations = {}
        for t, tag, instance, size, x, y, buf, equal in log["monitor"]:
            j = bisect_right(times, t)
            a, b = calls[j - 1], calls[j]
            assert a[1] == 3 and b[1] == 4 and a[2] == b[2] and tag == 7
            if (a[4], a[5]) not in cycles:
                s.require(False, "monitor cycle without source")
                details.setdefault("unpaired", []).append(
                    [a[4], a[5], size, x, y, equal]
                )
                continue
            assert size == n and x == y and equal
            i = cycles[a[4], a[5]]
            assert struct.unpack_from("=I", origin, i * n * 4)[0] == x
            key = "m" if names[a[2]] == "mic_sink" else "d"
            rx = next((r for r in rows[key] if tick(r) == tick(src[i])), None)
            if rx:
                order = "rx first" if rx["ns"] < t else "copy first"
                group = f"{key} {'driver' if a[3] else 'follower'} {order}"
                observations[group] = observations.get(group, 0) + 1
        details["monitor"] = observations
    return dict(s.result(), **details)


def replay():
    with TemporaryDirectory() as td, tarfile.open(archive) as f:
        f.extractall(td, filter="data")
        results = {}
        for case in sorted(Path(td).iterdir()):
            v = assess(case)
            results[case.name] = v
            print(
                case.name,
                v["verdict"],
                v["failures"],
                v.get("monitor"),
                v.get("first_sink_targets"),
            )
        assert len(results) == 10
    if "--record" in sys.argv:
        (root / "results.json").write_text(json.dumps(results, indent=2) + "\n")
    else:
        assert results == json.loads((root / "results.json").read_text())
    print("Checked diagnoses. Live acceptance failed.")


if __name__ == "__main__":
    replay()
