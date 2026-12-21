"""Bounded worker-free /256 fan-out diagnostic. Stop at first failed exercise."""

from bisect import bisect_left
from contextlib import ExitStack
from pathlib import Path
import gzip, json, struct, subprocess, time, sys
from matrix import Lab, REMOTE, Score, by, out, read, ticks


def run(stack, index, mode):
    producer = mode != "server"
    build = Path("target/pw-lab/build").resolve()
    assert (build / "src/pipewire/libpipewire-0.3.so.0").exists()
    f = Lab(stack, 256, private_build=build, audit_cycles=True, initial_256=True)
    names = ["generator"] + [f"rx{i}" for i in range(4 if mode == "small" else 24)]
    pids = {}
    for name in names:
        if producer and name == "generator":
            f.env["EDGE_LOG"] = "1"
        proc = f.start(
            out / "probe",
            str(f.server.pid),
            str(int(name == "generator")),
            "256",
            "1",
            "512",
            "0",
            name,
        )
        f.env.pop("EDGE_LOG", None)
        pids[name] = proc.pid
    deadline = time.monotonic() + 4
    while True:
        nodes = {v["props"]["node.name"]: k for k, v in by(f.dump(), "Node").items()}
        if all(k in nodes for k in names):
            break
        assert time.monotonic() < deadline
    assert not f.links()
    log = f.root / f"{f.server.pid}.node"
    assert log.is_file()
    for i, key in enumerate(names[1:]):
        f.run("pw-link", "-r", REMOTE, "generator:lane-0", key + ":lane-0")
        while True:
            server = f.cmd("D")
            if sum(k == "A" for k, _, _ in server) == i + 1:
                break
            assert time.monotonic() < deadline
        if any(k == "I" for k, _, _ in server):
            break
    names = names[: i + 2]
    # Include startup and eight full cycles after the last activation.
    while True:
        server = [(k, i, int(t)) for k, i, t in f.cmd("D")]
        on = [t for k, d, t in server if k == "A"]
        starts = [t for k, d, t in server if k == "S"]
        end = bisect_left(starts, on[-1]) + 8
        if len(starts) > end:
            break
        assert time.monotonic() < deadline
    rows = {k: read(f.root / f"timings-{pids[k]}") for k in names}
    raw = [e for e in struct.iter_unpack("=8Q", log.read_bytes()) if e[0]]
    client = {}
    if producer:
        for unit in ["node", "port", "filter"]:
            log = f.root / f"{pids['generator']}.{unit}"
            client[unit] = [
                e for e in struct.iter_unpack("=8Q", log.read_bytes()) if e[0]
            ]
    score = Score()
    for events in client.values():
        score.require(0 < len(events) < 8192, "client trace capacity")
    score.require(0 < len(raw) < 8192, "node trace capacity")
    score.check(
        len(on) == len(names) - 1 and not any(k == "P" for k, _, _ in server),
        "link lifetimes",
    )
    score.drivers(rows["generator"][:end], server, 256)
    driver = rows["generator"][0]["driver"]
    score.check(all(d == driver for k, d, t in server if k == "S"), "driver changed")
    first = {}
    for name, at in zip(names, [on[0]] + on, strict=True):
        origin = bisect_left(starts, at)
        count, bad, *_ = ticks(f.root / name)
        score.check(count >= end - origin and not bad, name + " capture")
        stream = rows[name][: end - origin]
        score.events(name, stream, 256, limit=512)
        score.check(len(stream) == end - origin, name + " count")
        score.require(
            origin == sum(r["ns"] < at for r in rows["generator"]), "mid-cycle"
        )
        first[name] = [nodes[name], at, origin, stream[0]["position"]]
        for j, r in enumerate(stream, origin):
            score.check(
                r["driver"] == driver
                and starts[j] <= r["ns"] < starts[j + 1]
                and r["position"] == rows["generator"][j]["position"],
                name + " cycle",
            )
            score.check(
                r["outputs" if name == "generator" else "inputs"] == 1,
                name + " missing",
            )
            score.check(r["finished"] * 48000 < 256 * 10**9, name + " late")
        v = json.loads(
            subprocess.check_output(
                [out / "verify", f.root / name, "256", "1", str(origin), str(end), "0"],
                input=f"{origin} 0\n",
                text=True,
            )
        )
        score.check(
            not v["wrong"] and v["checked"] == (end - origin) * 256, name + " PCM"
        )
        score.windows[name] = v
    xruns = f.xruns()
    score.check(not any(xruns.values()), "xrun")
    result = dict(
        score.result(),
        server=server,
        rows=rows,
        first=first,
        end=end,
        internal=raw,
        client=client,
        xruns=xruns,
    )
    with gzip.open(out / f"activation-{index}.json.gz", "xt") as file:
        json.dump(result, file, separators=(",", ":"))
    print(
        index,
        len(on),
        len(raw),
        result["verdict"],
        score.failures,
        score.blocked,
        flush=True,
    )
    assert result["verdict"] == "passed"


if __name__ == "__main__":
    mode = sys.argv[1] if len(sys.argv) > 1 else "server"
    assert mode in ("server", "producer", "small")
    for i in range(12):
        with ExitStack() as stack:
            run(stack, str(i) if mode == "server" else f"{mode}-{i}", mode)
