"""One explicit private case. Preserve the trace even on failed assertions."""

from array import array
from contextlib import ExitStack
from pathlib import Path
import json, os, struct, sys, time, zlib, math
import live
from live import worker, reference
from clock import Comparison, read
from identity import Score, signal, FRAMES


def capture(f, folder, meta):
    labels = f.names
    meta.update(
        nodes=f.nodes,
        links=f.events,
        server=[(k, i, int(t) if t.isdigit() else 0) for k, i, t in f.cmd("D")],
        audit=f.cmd("a"),
        load=os.getloadavg(),
    )
    if f.p is not None and f.p.poll() is None:
        meta["final"] = worker(f.wait(), f.id)
    meta["traces"] = {key: read(f.root / f"clock-{pid}") for key, pid in labels.items()}
    for key, pid in labels.items():
        if key == "rack":
            data = (f.root / f"planes-{pid}").read_bytes()
            length = len(meta["traces"][key])
            for j, name in enumerate(("input", "output")):
                raw = b"".join(
                    data[i * 16384 + j * 8192 : i * 16384 + j * 8192 + 4 * f.n]
                    for i in range(length)
                )
                (folder / name).write_bytes(zlib.compress(raw))
        else:
            raw = (f.root / key).read_bytes()
            done, status, _, _, peak = struct.unpack_from("=IIQQQ", raw)
            meta.setdefault("headers", {})[key] = [done, status, peak]
            (folder / key).write_bytes(zlib.compress(raw[32 : 32 + done * f.n * 4]))
    (folder / "trace.json").write_text(json.dumps(meta, separators=(",", ":")) + "\n")


def resources(pids):
    result = {}
    for label, pid in pids.items():
        path = Path(f"/proc/{pid}")
        if path.exists():
            t = (path / "stat").read_text().split()
            result[label] = [
                sum(map(int, t[13:15])),
                int(t[23]) * os.sysconf("SC_PAGE_SIZE"),
                os.sched_getscheduler(pid),
            ]
    return result


def experiment(folder, n, mixed, fanout, seed, pcm):
    with ExitStack() as stack:
        f = Comparison(stack, n, mixed, audit_cycles=True)
        f.setup()
        f.env["SHOAL_D5_IDENTITY"] = str(f.root / "identity")
        (f.root / "identity").write_bytes(pcm.tobytes())
        f.probe("generator", True, seconds=5)
        for name in ["direct", "witness"] + (["mic", "discord"] if fanout else []):
            f.probe(name, seconds=5)
        meta = dict(
            quantum=n,
            seed=seed,
            mixed=mixed,
            fanout=fanout,
            xruns_before=f.xruns(),
            checkpoints={},
        )
        pins = {}
        if fanout:
            for sink, name in [("mic_sink", "mic"), ("discord_mic_sink", "discord")]:
                pins[name] = [
                    next(
                        p
                        for p in f.run("pw-link", "-r", live.REMOTE, d).splitlines()
                        if p.startswith(sink + ":") and p.endswith("FL")
                    )
                    for d in ("-i", "-o")
                ]

        def checkpoint(frames):
            def ready(s):
                w = worker(s, f.id)
                assert not w["fault"], w
                assert w["pid"] == f.names["rack"] and w["render_permitted"]
                return w["native"]["samples"] >= frames

            w = worker(f.wait(ready, timeout=5), f.id)
            meta["checkpoints"][frames] = dict(native=w["native"], links=f.links())

        src = "generator:lane-0"
        out = f.pin("outputs")
        pids = dict(f.names, server=f.server.pid, manager=f.p.pid)
        meta["start"] = resources(pids)
        begin = time.monotonic_ns()
        try:
            f.link(src, f.pin("inputs"))
            f.link(out, "direct:lane-0")
            f.link(src, "witness:lane-0")
            if fanout:
                checkpoint(24000)
                for name, (sink, monitor) in pins.items():
                    f.link(out, sink)
                    f.link(monitor, name + ":lane-0")
                checkpoint(96000)
                for name, (sink, monitor) in reversed(pins.items()):
                    f.link("-d", monitor, name + ":lane-0")
                    f.link("-d", out, sink)
            checkpoint(FRAMES + n)
            meta["finish"] = resources(pids)
            meta["elapsed_ns"] = time.monotonic_ns() - begin
            meta["xruns_after"] = f.xruns()
        finally:
            capture(f, folder, meta)
        f.stop()


def score(folder, pcm, *, wet_reference=None):
    m = json.loads((folder / "trace.json").read_text())
    n = m["quantum"]
    count = FRAMES // n
    rows = m["traces"]
    s = Score()
    required = {"generator", "rack", "direct", "witness"}
    if m["fanout"]:
        required.update(("mic", "discord"))
    s.require(set(rows) == required, "missing or unexpected trace")
    events = m["server"]
    src = rows["generator"][:count]
    s.check(len(src) == count, "short source")
    s.drivers(src, events, n)
    for key, stream in rows.items():
        s.events(key, stream, n)
        if key != "rack":
            done, status, peak = m["headers"][key]
            s.check(
                not status and peak * 48000 < n * 10**9, key + " probe failure or late"
            )
        s.check(
            all(e["outputs" if key == "generator" else "inputs"] == 1 for e in stream),
            key + " missing plane",
        )
    s.check(
        all(v == m["xruns_before"].get(k, 0) for k, v in m["xruns_after"].items()),
        "xrun count",
    )
    s.check(not m["final"]["fault"], "worker fault")
    v = m["final"]["native"]
    s.check(not v["late"], "late render")
    s.require(
        not v["progress"]["drops"] and not v.get("metadata_lost"), "report overflow"
    )
    checkpoints = list(m["checkpoints"].values())
    original = checkpoints[0]["links"]
    s.check(
        len(original) == 3
        and all(original.items() <= cp["links"].items() for cp in checkpoints),
        "surviving link changed",
    )
    s.check(
        v["version"] == 2
        and v["samples"] >= FRAMES
        and v["progress"]["samples"] == v["samples"],
        "invalid progress",
    )

    def samples(key):
        return array("f", zlib.decompress((folder / key).read_bytes()))

    # The source and the rack are the first edge. Both owe frame zero.
    s.pcm("generator", samples("generator")[:FRAMES], pcm[:FRAMES])
    s.edge(
        "input", src, rows["rack"][:count], samples("input")[:FRAMES], pcm, 0, count, n
    )
    if wet_reference is None and m["mixed"]:
        wet_reference = reference(pcm[:FRAMES].tobytes(), n)
    expected = wet_reference[:] if m["mixed"] else pcm[:FRAMES]
    for i in range(FRAMES):
        expected[i] *= (0.75 if m["mixed"] else -0.5) * min(1, (i + 1) / 240)
    s.pcm("output", samples("output")[:FRAMES], expected, 1e-5)
    s.check(max(map(abs, expected)) > 0.01, "unexercised signal")
    # Match activation to the first independently scheduled source cycle.
    # A command alone cannot establish an obligation.
    lifetimes = {}
    for k, i, t in events:
        if k == "L":
            s.require(i not in lifetimes, "link ID reuse")
            lifetimes[i] = [None, None]
        if k == "A" and i in lifetimes:
            # A pause of an existing link does not end its obligation.
            if lifetimes[i][0] is None:
                lifetimes[i][0] = t
            else:
                s.require(False, "pause and reactivation")
        if k == "R" and i in lifetimes and lifetimes[i][1] is None:
            lifetimes[i][1] = t
    s.require(len(lifetimes) == (7 if m["fanout"] else 3), "link coverage")
    for (oid, (on, _)), (begin, finish, *args) in zip(lifetimes.items(), m["links"]):
        s.require(on is not None and begin <= on <= finish, "ambiguous link command")
    windows = {}
    for key, j in [("direct", 1), ("witness", 2), ("mic", 4), ("discord", 6)]:
        if key not in rows:
            continue
        if j >= len(lifetimes) or not list(lifetimes.values())[j][0]:
            s.require(False, key + " activation missing")
            continue
        on, off = list(lifetimes.values())[j]
        start = sum(r["ns"] < on for r in src)
        end = sum(r["ns"] < off for r in src) if off else count
        for boundary, index in ((on, start), (off, end)):
            if boundary and index < len(src):
                row = src[index]
                s.require(
                    any(
                        k == "S" and i == row["driver"] and boundary <= t <= row["ns"]
                        for k, i, t in events
                    ),
                    key + " link changed during cycle",
                )
        windows[key] = [start, end]
        s.check(
            not off if key in ("direct", "witness") else bool(off),
            key + " link lifetime",
        )
        eligible = (
            rows[key]
            if off
            else [
                r
                for r in rows[key]
                if r["ns"]
                < (
                    rows["generator"][count]["ns"]
                    if len(rows["generator"]) > count
                    else math.inf
                )
            ]
        )
        if key == "direct":
            s.check(
                all(r["outputs"] == 1 for r in rows["rack"][start:end]),
                "rack output unavailable",
            )
        s.edge(
            key,
            src,
            eligible,
            samples(key)[: len(eligible) * n],
            pcm if key == "witness" else expected,
            start,
            end,
            n,
            0 if key == "witness" else 1e-5,
        )
    result = dict(
        s.result(),
        obligations=windows,
        progress=v["progress"],
        peak_ns=v["peak_render_ns"],
    )
    return result


if __name__ == "__main__":
    quantum, dsp, mode = sys.argv[1:]
    n = int(quantum)
    assert (
        n in (256, 1024) and dsp in ("gain", "mixed") and mode in ("direct", "fanout")
    )
    speech = array("f", (live.out / "input.f32").read_bytes())
    live.out = live.out / "contract"
    folder = live.out / ("-".join(sys.argv[1:]))
    folder.mkdir()
    seed = 0x44550000 + n + int(mode == "fanout")
    pcm = signal(seed, 0, 240000, speech)
    experiment(folder, n, dsp == "mixed", mode == "fanout", seed, pcm)
    result = score(folder, pcm)
    (folder / "score.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps(result))
    assert result["verdict"] == "passed", result["verdict"]
