"""One matched condition per process. Abort the campaign on shared disruption."""

import matrix as a
from matrix import (
    ExitStack,
    live,
    Lab,
    by,
    ask,
    Score,
    Path,
    read,
    time,
    json,
    sys,
    gzip,
)
from array import array
import signal, os


def trial(stack, n, kind, busy, m):
    a.widths[:] = [1, 1]
    doc = a.document()
    service = kind != "child"
    args = dict(initial_256=n == 256, audit_cycles=True)
    f = (
        live.Live(stack, n, False, document=doc, **args)
        if service
        else Lab(stack, n, **args)
    )
    lab = f.lab if service else f
    ids = [r["plan"]["id"] for r in doc["racks"]]
    if service:

        def state(s, i):
            return live.worker(s, ids[i])

        s = f.wait(lambda s: all(state(s, i).get("native") for i in range(2)))
        pair = [state(s, i) for i in range(2)]
        m["pids"] = [w["pid"] for w in pair]
        assert all(w["render_permitted"] for w in pair)
        nodes = by(f.dump(), "Node")

        def pin(i, d):
            name = nodes[pair[i]["binding"]["node"]["id"]]["props"]["node.name"]
            port = doc["racks"][i]["plan"][d + "s"][0]["port"]["id"]
            return name + ":port-" + port.replace("-", "")

    else:
        f.env["SHOAL_GENERIC_FILTER"] = "1"
        m["pids"] = [f.spawn((i, 1, 1)).pid for i in [2, 3]]

        def pin(i, d):
            return str(f.nodes[2 + i][2][d, 0][0])

        f.voice = False
    probes = m["probes"] = {}
    for name in ["generator", "line", "witness", "second", "target"]:
        probes[name] = live.Live.probe(
            f, name, name in ["generator", "second"], seconds=10
        ).pid
    assert not lab.links()

    def link(src, dst):
        f.run("pw-link", "-r", a.REMOTE, src, dst)

    link("generator:lane-0", pin(0, "input"))
    link(pin(0, "output"), "line:lane-0")
    link("generator:lane-0", "witness:lane-0")
    keep = m["keep"] = lab.links()
    if busy:
        link("second:lane-0", pin(1, "input"))
        link(pin(1, "output"), "target:lane-0")
    before = m["before"] = lab.links()
    assert (
        len(keep) == 3
        and keep.items() <= before.items()
        and len(before) == 3 + 2 * busy
    )

    def samples(name):
        count, bad, *_ = a.ticks(f.root / name)
        data = array("f")
        with (f.root / name).open("rb") as file:
            file.seek(32)
            data.fromfile(file, n * count)
        return data, bad

    def check(phase):
        events = [(k, i, int(t)) for k, i, t in f.cmd("D")]
        rows = {k: read(f.root / f"timings-{pid}") for k, pid in probes.items()}
        m[phase] = info = dict(
            events=events, rows=rows, xruns=lab.xruns(), links=lab.links()
        )
        active = [t for k, i, t in events if k == "A"]
        assert len(active) == len(before)
        driver = rows["generator"][0]["driver"]
        starts = [t for k, i, t in events if k == "S" and i == driver]
        origins = [sum(t < at for t in starts) for at in active]
        assert origins[0] == 0
        s = Score()
        end = len(starts) - 1
        s.drivers(rows["generator"][:end], events, n)
        s.check(keep.items() <= info["links"].items(), "survivor serials")
        s.check(not any(info["xruns"].values()), "xruns")
        s.check(
            not any(k in ("P", "R") and i in keep for k, i, _ in events),
            "surviving links paused",
        )
        sources = {}
        for index, key in enumerate(probes):
            if index >= 3 and not busy:
                break
            origin = origins[index]
            victim = index >= 3 and phase == "incident"
            data, bad = samples(key)
            required = end - origin if not victim else min(end - origin, len(data) // n)
            stream = rows[key][:required]
            s.check(len(stream) == required and not bad, key + " coverage")
            s.events(key, stream, n, limit=65536)
            for j, r in enumerate(stream, origin):
                s.check(
                    r["driver"] == driver and starts[j] <= r["ns"] < starts[j + 1],
                    key + " cycle",
                )
                s.check(r["finished"] * 48000 < n * 10**9, key + " deadline")
                s.check(
                    bool(r["outputs"] | r["inputs"]) or victim, key + " missing plane"
                )
            if key in ("generator", "second"):
                sources[key] = data
                continue
            src = "second" if key == "target" else "generator"
            delta = (origin - origins[3 if key == "target" else 0]) * n
            expected = array("f")
            for i, x in enumerate(sources[src][delta : delta + n * required]):
                value = (
                    x if key == "witness" else -0.5 * x * min(1, (delta + i + 1) / 240)
                )
                if (
                    victim
                    and key == "target"
                    and stream[i // n]["ns"] >= m["injected"]
                    and data[i] == 0
                ):
                    value = 0
                expected.append(value)
            s.check(len(expected) == n * required, key + " source coverage")
            s.pcm(key, data[: n * required], expected, 0 if key == "witness" else 1e-5)
        info.update(s.result())
        print(
            phase,
            info["verdict"],
            info["failures"],
            info["blocked"],
            info["windows"],
            flush=True,
        )
        assert info["verdict"] == "passed"

    # This interval is scored from the first eligible sample, including start.
    time.sleep(0.85 if busy else 2.1)
    check("control")
    if kind in ("child", "service"):
        return
    old = pair[1]
    pid = old["pid"]
    assert Path(f"/proc/{pid}/stat").read_text().split()[3] == str(f.p.pid)
    m["injected"] = time.monotonic_ns()
    os.kill(
        pid,
        dict(kill=signal.SIGKILL, stall=signal.SIGSTOP, callback=signal.SIGUSR1)[kind],
    )
    s = f.wait(lambda s: state(s, 1)["state"] == "quarantined", timeout=5)
    m["ms"] = (time.monotonic_ns() - m["injected"]) / 1e6
    m["fault"] = state(s, 1)["fault"]
    assert state(s, 1)["restart_required"] and not state(s, 1)["render_permitted"]
    assert not Path(f"/proc/{pid}").exists() and m["ms"] < 2000
    assert state(s, 0)["pid"] == pair[0]["pid"]
    assert lab.links() == keep
    f.edit("rack-restart", ids[1])
    s = f.wait(lambda s: state(s, 1).get("native"))
    new = state(s, 1)
    m["restart"] = new["generation"]
    assert new["generation"] > old["generation"] and not new["native"]["samples"]
    assert state(s, 0)["pid"] == pair[0]["pid"] and lab.links() == keep
    time.sleep(0.25)
    check("incident")
    print(kind, m["ms"], m["fault"])


if __name__ == "__main__":
    n, kind, index = sys.argv[1:]
    n = int(n)
    assert n in (256, 1024) and kind in (
        "child",
        "service",
        "kill",
        "stall",
        "callback",
    )
    busy = index != "0"
    m = dict(n=n, kind=kind, busy=busy)
    with gzip.open(a.out / f"shared-{n}-{kind}-{index}.json.gz", "xt") as log:
        try:
            with ExitStack() as stack:
                trial(stack, n, kind, busy, m)
            m["pass"] = True
        finally:
            json.dump(m, log, separators=(",", ":"))
