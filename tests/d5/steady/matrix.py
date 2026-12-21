"""Fresh verified diagnostic only. Compare one topology, with no retries."""

from contextlib import ExitStack
from pathlib import Path
from bisect import bisect_left
import sys, json, math, os, time, struct, subprocess, uuid, gzip

sys.path.insert(0, "tests/d5")
import live, contract
from clock import read
from identity import Score
from lab import Lab, by, REMOTE, ask

out = live.out = Path("target/d5/steady")
widths = [1] * 3 + [2] * 6


def uid():
    return str(uuid.uuid4())


def document():
    doc = json.loads(Path("target/d5/voice.json").read_text())
    doc.update(racks=[], chains=[], nodes=[], routes=[])
    for k, w in enumerate(widths):
        p = dict(id=uid(), inputs=[], outputs=[], stages=[])
        for j in range(w):
            ch = ("FL", "FR")[j] if w == 2 else None
            a = uid()
            p["inputs"].append(
                dict(port=dict(id=a, label=f"In {j+1}", channel=ch), gain_db=0)
            )
            p["outputs"].append(
                dict(
                    port=dict(id=uid(), label=f"Out {j+1}", channel=ch),
                    sends=[dict(source=a, coefficient=-0.5)],
                    trim_db=0,
                    mute=False,
                    dry_input=a,
                    bypass=False,
                )
            )
        doc["nodes"].append(
            dict(key=p["id"], selector=dict(rack=dict(id=p["id"])), position=None)
        )
        doc["racks"].append(dict(name=f"Line {k+1}", plan=p))
    return doc


def ticks(path):
    with path.open("rb") as file:
        return struct.unpack("=IIQQQ", file.read(32))


def acquire(stack, n, mode, seconds, m, *, private_build=None):
    voice = m.get("voice")
    doc = (
        json.loads(Path("target/d5/voice.json").read_text())
        if voice and mode == "service"
        else document()
    )
    plans = [r["plan"] for r in doc["racks"]]
    asym = m.get("asym")
    if asym:
        p = plans[0]
        p["outputs"].pop()
        p["outputs"][0]["sends"].append(
            dict(source=p["inputs"][2]["port"]["id"], coefficient=0.25)
        )
    service = mode == "service"
    options = dict(audit_cycles=True, initial_256=n == 256)
    if private_build is not None:
        options["private_build"] = private_build
    f = (
        live.Live(stack, n, False, document=doc, **options)
        if service
        else Lab(stack, n, **options)
    )
    lab = f.lab if service else f
    pids = m["pids"] = {"server": f.server.pid}
    if service:
        del f.env["SHOAL_D5_PRIVATE"]
        pids["manager"] = f.p.pid
        state = f.wait(
            lambda s: all(live.worker(s, p["id"]).get("native") for p in plans),
            timeout=8,
        )
        names = [node["props"]["node.name"] for node in by(f.dump(), "Node").values()]
        for i, p in enumerate(plans):
            w = live.worker(state, p["id"])
            assert w["render_permitted"] and not w["fault"]
            pids[f"r{i}"] = w["pid"]
            p["name"] = next(name for name in names if p["id"] in name)
    if private_build is not None:
        f.env["EDGE_LOG"] = "1"
    if mode == "child":
        if asym:
            lab.host = out / "sum"
        f.env["SHOAL_GENERIC_FILTER"] = "1"
        for i, w in enumerate(widths):
            pids[f"r{i}"] = lab.spawn((i + 2, w, 2 if asym else w)).pid
    cap = math.ceil((seconds + 12) * 48000 / n)
    if voice:
        import activity

        assert seconds == 3
        cap = 6 * 48000 // n
        f.env["SHOAL_D5_IDENTITY"] = str(f.root / "speech")
        (f.root / "speech").write_bytes(activity.voice(n).tobytes())
    probes = m["probes"] = dict(
        generator=sum(widths), witness=sum(widths), line=sum(widths), mirror=1
    )
    if asym:
        probes["line"] = 2
    for key, width in probes.items():
        proc = f.start(
            out / "probe",
            str(f.server.pid),
            str(int(key == "generator")),
            str(n),
            str(width),
            str(cap),
            "1" if voice else "0",
            key,
        )
        pids[key] = proc.pid
        for _ in range(100):
            if any(
                node["props"]["node.name"] == key
                for node in by(f.dump(), "Node").values()
            ):
                break
            assert proc.poll() is None
        else:
            raise AssertionError(key)
    if private_build is not None:
        del f.env["EDGE_LOG"]
    assert not lab.links()
    before = lab.xruns()
    edges = m["edges"] = []

    def link(a, b):
        t = time.monotonic_ns()
        f.run("pw-link", "-r", REMOTE, a, b)
        # pw-link can exit before ACTIVE. Include the actual server
        # acknowledgement in this transaction and keep the original exit.
        exited = time.monotonic_ns()
        while True:
            events = f.cmd("D")
            ids = [i for k, i, _ in events if k == "L"]
            if len(ids) == len(edges) + 1 and any(
                k == "A" and i == ids[-1] for k, i, _ in events
            ):
                break
            assert time.monotonic_ns() - t < 2_000_000_000
        m.setdefault("exits", []).append(exited)
        edges.append([a, b, t, time.monotonic_ns()])

    c = 0
    for i, w in enumerate(widths):

        def pin(d):
            if service:
                p = plans[i]
                return (
                    p["name"] + ":port-" + p[d + "s"][j]["port"]["id"].replace("-", "")
                )
            return str(lab.nodes[i + 2][2][d, j][0])

        for j in range(w):
            src = f"generator:lane-{c}"
            link(src, f"witness:lane-{c}")
            if mode != "direct":
                link(src, pin("input"))
                if asym and j == 2:
                    continue
                src = pin("output")
            if asym and j == 2:
                continue
            link(src, f"line:lane-{c}")
            if not c:
                link(src, "mirror:lane-0")
            c += 1
    links = m["links"] = lab.links()
    assert len(edges) == len(links)
    for proc, spec in lab.groups.items():
        mask = (1 << spec[0][1]) - 1
        ask(proc, f"s {mask} {(1<<spec[0][2])-1}")
    start = time.monotonic()
    cpu = contract.resources(pids)
    if service and m.get("exercise"):
        import activity

        getattr(activity, m["exercise"])(stack, f, m, out / m["name"])
        assert time.monotonic() - start < seconds
    while time.monotonic() - start < seconds + 2 * n / 48000:
        time.sleep(0.1)
        if any(ticks(f.root / key)[1] for key in probes):
            break
    elapsed = m["elapsed"] = time.monotonic() - start
    m["usage"] = {
        k: [
            round(100 * (v[0] - cpu[k][0]) / elapsed / os.sysconf("SC_CLK_TCK"), 3),
            *v[1:],
        ]
        for k, v in contract.resources(pids).items()
    }
    m["headers"] = {key: ticks(f.root / key) for key in probes}
    m["native"] = [ask(proc, "e") for proc in lab.groups]
    if service:
        state = f.wait()
        m["workers"] = [live.worker(state, p["id"]) for p in plans]
    m["stable"] = links == lab.links()
    m["xruns"] = {
        k: v - before.get(k, 0) for k, v in lab.xruns().items() if v != before.get(k, 0)
    }
    server = [(k, i, int(t) if t.isdigit() else 0) for k, i, t in f.cmd("D")]
    if service:
        f.stop()
    for proc in list(lab.groups):
        lab.close(proc)
    rows = {
        k: read(f.root / f"timings-{pid}")
        for k, pid in pids.items()
        if k in probes or service and k.startswith("r")
    }
    return f.root, rows, server


def score(m, root, rows, server):
    n = m["quantum"]
    wet = m["mode"] != "direct"
    s = Score()
    s.check(m["stable"] and not m["xruns"], "links or xruns")
    s.check(m["elapsed"] >= m["seconds"], "short run")
    driver = rows["generator"][0]["driver"]
    starts = [t for k, d, t in server if k == "S" and d == driver]
    links = [(d, t) for k, d, t in server if k == "L"]
    assert len(links) == len(m["edges"])
    s.check(not any(k == "P" for k, _, _ in server), "paused")
    on = []
    for (d, t), (_, _, a, b) in zip(links, m["edges"]):
        active = [at for k, i, at in server if k == "A" and i == d]
        s.require(a <= t <= b and len(active) == 1, "activation")
        s.require(
            a <= active[0] <= b
            and bisect_left(starts, active[0])
            == bisect_left([r["ns"] for r in rows["generator"]], active[0]),
            "mid-cycle link",
        )
        on.append(bisect_left(starts, active[0]))
    end = m["headers"]["generator"][0]
    # Freeze at a specified duration from final link activation. Extra captured cycles guard coverage.
    end = min(end, len(starts) - 1, max(on) + math.ceil(m["seconds"] * 48000 / n))
    m["end"] = end
    s.require(end - max(on) >= math.ceil(m["seconds"] * 48000 / n), "duration")
    s.drivers(rows["generator"][:end], server, n)
    origins = {"generator": [], "line": [], "witness": [], "mirror": []}
    ramps = []
    it = iter(on)
    for i, w in enumerate(widths):
        ins = []
        for j in range(w):
            first = next(it)
            origins["generator"].append(first)
            origins["witness"].append(first)
            if wet:
                ins.append(next(it))
            if m.get("asym") and j == 2:
                continue
            origins["line"].append(next(it))
            if not i and not j:
                origins["mirror"].append(next(it))
        if wet:
            ramps.extend([min(ins)] * w)
            origins[f"r{i}"] = ins
    m["starts"] = origins
    m["driver"] = driver
    m["ns"] = {}
    for k, data in rows.items():
        first = origins[k]
        origin = min(first)
        length = end - origin
        data = data[:length]
        s.events(k, data, n, limit=65536)
        s.check(len(data) == length, k + " count")
        dur = sorted(e["finished"] for e in data)
        m["ns"][k] = [dur[math.ceil(x * len(dur)) - 1] for x in (0.5, 0.95, 0.99, 1)]
        s.check(max(dur) * 48000 < n * 10**9, k + " deadline")
        for b, e in enumerate(data, origin):
            s.check(
                e["driver"] == driver
                and starts[b] <= e["ns"] < starts[b + 1]
                and e["position"] == rows["generator"][b]["position"],
                k + " cycle",
            )
            mask = e["outputs" if k == "generator" else "inputs"]
            s.check(
                all(b < at or mask >> j & 1 for j, at in enumerate(first)), k + " plane"
            )
            if k.startswith("r"):
                c = sum(widths[: int(k[1:])])
                s.check(
                    all(
                        b < origins["line"][c + j] or e["outputs"] >> j & 1
                        for j in range(2 if m.get("asym") else len(first))
                    ),
                    k + " output",
                )
        if k not in m["headers"]:
            continue
        count, bad, *_ = m["headers"][k]
        s.check(not bad and count >= length, k + " capture")
        effect = wet and k in ("line", "mirror")
        if m.get("voice") or (effect and ("edits" in m or m.get("asym"))):
            continue
        spec = "".join(
            f"{a} {ramps[j] if effect else 0}\n" for j, a in enumerate(first)
        )
        v = json.loads(
            subprocess.check_output(
                [
                    out / "verify",
                    root / k,
                    str(n),
                    str(len(first)),
                    str(origin),
                    str(end),
                    str(int(effect)),
                ],
                text=True,
                input=spec,
            )
        )
        s.check(
            not v["wrong"] and v["checked"] == sum((end - a) * n for a in first),
            k + " PCM",
        )
        s.windows[k] = v
    for group in m["native"]:
        for r in group:
            s.check(
                r["driver"] == driver
                and not any(
                    r[k]
                    for k in ["bad", "missing", "gaps", "changes", "late", "faults"]
                ),
                "native",
            )
    for i, w in enumerate(m.get("workers", [])):
        s.check(
            w["pid"] == m["pids"][f"r{i}"] and w["render_permitted"] and not w["fault"],
            "worker",
        )
        v = w["native"]
        s.check(not v["late"] and not v["invalid_inputs"], "native fault")
        s.require(not v["metadata_lost"] and not v["progress"]["drops"], "metadata")
    if m.get("asym") and wet:
        import activity

        activity.asymmetric(m, root, s)
    if m.get("voice"):
        import activity

        activity.mixed(m, root, s)
    if "edits" in m:
        import activity

        activity.verify(m, root, s)
    return s.result()


def run(n, mode, seconds, exercise=""):
    assert (
        n in (256, 1024)
        and mode in ("direct", "service", "child")
        and 0 < seconds <= 600
    )
    name = f"matrix-{n}-{mode}-{seconds}"
    if exercise:
        assert exercise in ("edits", "churn", "mono", "mixed", "sum")
        widths[:] = [3] if exercise == "sum" else [1]
        name += "-" + exercise
    folder = out / name
    folder.mkdir()
    m = dict(mode=mode, quantum=n, seconds=seconds)
    if exercise == "sum":
        m["asym"] = True
    if exercise == "mixed":
        m["voice"] = True
    if exercise in ("edits", "churn"):
        m.update(exercise=exercise, name=name)
    with ExitStack() as stack:
        try:
            root, rows, server = acquire(stack, n, mode, seconds, m)
            with gzip.open(folder / "trace.json.gz", "wt", compresslevel=2) as file:
                json.dump([server, rows], file, separators=(",", ":"))
            m.update(score(m, root, rows, server))
        finally:
            (folder / "result.json").write_text(json.dumps(m, indent=1) + "\n")
    print(name, m["verdict"], m["failures"], m["blocked"], m["windows"])
    assert m["verdict"] == "passed"


if __name__ == "__main__":
    run(int(sys.argv[1]), sys.argv[2], int(sys.argv[3]), *sys.argv[4:])
