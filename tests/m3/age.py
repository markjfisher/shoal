"""Short activation probes. Run from repository root on a private M0 server."""

import json, os, sys, struct, time
from pathlib import Path
from lab import Lab, ExitStack, ask, by
from decode import reference

EDGE = [(0, 1), (0, 2), (2, 6), (0, 3), (3, 4), (4, 7), (0, 5), (5, 8)]
HEAD = struct.Struct("=32Q")
PAIR = struct.Struct("=512f")


def system():
    cpu = list(map(int, Path("/proc/stat").read_text().splitlines()[0].split()[1:9]))
    return dict(
        cpu=cpu,
        pressure=Path("/proc/pressure/cpu").read_text().splitlines()[0],
        load=os.getloadavg(),
        time=time.time(),
    )


def capture(folder, mode, *, private_build=None, collect=None):
    assert mode in ("rust", "c", "dsp")
    folder.mkdir()
    start = system()
    with ExitStack() as stack:
        f = Lab(stack, 256, private_build=private_build)
        f.host = Path("target/m3b/age-" + mode).resolve()
        for i in [0, 1, 6, 7, 8, 2, 3, 4, 5]:
            f.spawn((i, int(i != 0), int(i in (0, 2, 3, 4, 5))))
        links = []
        for a, b in EDGE:
            start_link = time.monotonic_ns()
            f.link(a, b)
            links.append((a, b, start_link, time.monotonic_ns()))
        time.sleep(0.25)
        rows = f.dump()
        nodes = by(rows, "Node")
        ports = by(rows, "Port")
        graph = {}
        for i, (oid, _, pins) in f.nodes.items():
            node = nodes[oid]
            graph[i] = dict(
                oid=oid,
                state=node["state"],
                driver=node["props"].get("node.driver-id"),
                async_node=node["props"].get("node.async"),
                process=node["params"]["ProcessLatency"],
                ports={d: ports[k]["params"] for (d, j), (k, s) in pins.items()},
            )
        edges = [
            dict(
                state=v["state"],
                src=v["output-node-id"],
                dst=v["input-node-id"],
                format=v["format"],
                async_link=v["props"].get("link.async"),
            )
            for v in by(rows, "Link").values()
        ]
        time.sleep(0.31)
        for p in reversed(f.groups):
            ask(p, "z")
        for i in f.nodes:
            (folder / str(i)).write_bytes((f.root / f"age-{i}").read_bytes())
        doc = dict(
            mode=mode,
            ramp={"rust": "step", "c": "linear", "dsp": "none"}[mode],
            graph=graph,
            edges=edges,
            links=links,
            start=start,
            end=system(),
            xruns=f.xruns(),
        )
        (folder / "graph.json").write_text(json.dumps(doc))
        if collect:
            collect(f, folder)
        for p in list(f.groups):
            f.close(p)


def records(path):
    data = path.read_bytes()
    n, trigger = struct.unpack_from("=II", data)
    assert 0 < n <= 512 and len(data) == 8 + n * (HEAD.size + PAIR.size)
    for j in range(n):
        p = 8 + j * (HEAD.size + PAIR.size)
        h = HEAD.unpack_from(data, p)
        assert h[0] == j and h[10] == 256
        y = PAIR.unpack_from(data, p + HEAD.size)
        yield h, y[:256], y[256:]


def analyse(folder):
    doc = json.loads((folder / "graph.json").read_text())
    nodes = doc["graph"]
    edges = doc["edges"]
    assert all(
        v["state"] == "running" and not v["async_node"] and not v["process"]
        for v in nodes.values()
    )
    assert all(
        p["Latency"]
        and all(
            not x for row in p["Latency"] for k, x in row.items() if k != "direction"
        )
        and p["Format"][0]["format"] == "F32P"
        for v in nodes.values()
        for p in v["ports"].values()
    )
    assert all(v["state"] == "active" and not v["async_link"] for v in edges)
    assert {(nodes[str(a)]["oid"], nodes[str(b)]["oid"]) for a, b in EDGE} == {
        (v["src"], v["dst"]) for v in edges
    }
    cpu = [b - a for a, b in zip(doc["start"]["cpu"], doc["end"]["cpu"])]
    summary = dict(
        case=folder.name,
        busy_pct=round(100 * (1 - (cpu[3] + cpu[4]) / sum(cpu)), 2),
        load=round(doc["start"]["load"][0], 2),
        psi_us=int(doc["end"]["pressure"].split("=")[-1])
        - int(doc["start"]["pressure"].split("=")[-1]),
        xruns=sum(doc["xruns"].values()),
    )
    events = {}
    times = {}
    policies = set()
    checks = deps = inversions = 0
    # Early C controls used constant gain, later ones include a startup fade.
    ramp = doc["ramp"]
    gains = []
    level = 0.0
    for j in range(256):
        level = level + 1 / 240 if j < 239 else 1.0
        gains.append(level if ramp == "step" else min(1.0, (j + 1) / 240))
    tails = 0
    last = {}

    def add(name, h):
        if name not in events:
            events[name] = [h[0], h[1], 0]
        events[name][2] += 1

    for key, v in nodes.items():
        i = int(key)
        g = 0.25 if i == 7 else -0.5 if i in (4, 6, 8) else 1
        trigger = 0
        for h, x, y in records(folder / key):
            (
                seq,
                at,
                tick,
                driver,
                flags,
                state,
                epoch,
                entry,
                end,
                finish,
                n,
                policy,
            ) = h[:12]
            policies.add(policy)
            assert (i, at) not in times
            times[i, at] = (h, x, y)
            last[i] = at
            assert driver == v["driver"] and finish == at
            if seq and (i, at - 256) not in times:
                add(key + ".gap", h)
            if not h[22] and h[25]:
                add(key + ".queued_unbound", h)
            if i and not h[15]:
                add(key + ".input_absent", h)
            if not h[25] and h[22]:
                add(key + ".output_absent", h)
            if (
                h[15]
                and not trigger
                and any(a != b * g for a, b in zip(x, reference(0, at, False)))
            ):
                trigger = seq + 1
            for base in (12, 22):
                if not h[base + 3]:
                    continue
                checks += 1
                assert entry <= h[base + 1] <= h[base + 2] <= end
                if doc["mode"] != "dsp":
                    if h[base + 4 : base + 8] != (0, 1024, 4, 0) or h[base + 9]:
                        add(key + ".chunk_or_queue", h)
            if h[25]:
                if i == 0:
                    expected = reference(0, at, False)
                elif ramp != "none" and not seq:
                    expected = PAIR_HALF.unpack(
                        PAIR_HALF.pack(*(-0.5 * a * gains[k] for k, a in enumerate(x)))
                    )
                else:
                    expected = tuple(-0.5 * a for a in x)
                if expected != y:
                    add(key + ".render", h)
        assert trigger == struct.unpack_from("=II", (folder / key).read_bytes())[1]
    starts = {}
    for a, b in EDGE:
        if b in (6, 7, 8):
            first = next(h for (j, t), (h, x, y) in times.items() if j == a and h[25])
            receive = next(h for (j, t), (h, x, y) in times.items() if j == b)
            starts[f"{a}>{b}"] = receive[1] - first[1]
        for (i, at), (h, x, y) in times.items():
            if i != b or not h[15]:
                continue
            if (a, at) not in times:
                if at > last[a]:
                    # Sequential disarming can leave a final receiver-only
                    # frame. Check its absolute signal but mark the missing
                    # simultaneous producer evidence separately.
                    tails += 1
                    gain = 0.25 if b == 7 else -0.5 if b in (4, 6, 8) else 1.0
                    if x != tuple(t * gain for t in reference(0, at, False)):
                        prev = times.get((a, at - 256))
                        kind = (
                            "previous_tail"
                            if prev and prev[0][25] and x == prev[2]
                            else "other_tail"
                        )
                        add(f"{a}>{b}." + kind, h)
                    continue
                add(f"{a}>{b}.no_clock_match", h)
                continue
            deps += 1
            p, _, out = times[a, at]
            inversions += int(p[8] > h[7] or p[2] != h[2])
            if p[25] and x == out:
                continue
            prev = times.get((a, at - 256))
            kind = "previous" if prev and prev[0][25] and x == prev[2] else "other"
            add(f"{a}>{b}." + kind, h)
    return dict(
        **summary,
        starts=starts,
        tails=tails,
        checks=checks,
        policies=sorted(policies),
        deps=deps,
        inversions=inversions,
        events=events,
    )


PAIR_HALF = struct.Struct("=256f")
if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] != "decode":
        capture(Path(sys.argv[1]), sys.argv[2])
    else:
        assert sys.argv[1] == "decode" and len(sys.argv) > 2
        failed = False
        for name in sys.argv[2:]:
            result = analyse(Path(name))
            print(json.dumps(result))
            failed |= bool(result["events"] or result["xruns"] or result["inversions"])
        sys.exit(int(failed))
