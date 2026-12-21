"""One fixed, disposable case per invocation. No other remotes or devices."""

from contextlib import ExitStack
from replay import assess
from pathlib import Path
import json, sys, time, struct

sys.path.insert(0, "tests/d5")
import live
from clock import Comparison
from contract import capture
from identity import FRAMES, signal
from lab import Lab, REMOTE

base = Path("target/d5/sink")
paths = {"m": "mic_sink", "d": "discord_mic_sink"}
cases = {
    # quantum, attach order, reverse registration, initial 256, worker, journal
    "minimal": (1024, "m", False, False, False, True),
    "roles": (1024, "dm", False, False, False, True),
    "single": (1024, "d", False, False, False, True),
    "pair": (1024, "md", False, False, False, True),
    "reverse": (1024, "dm", False, False, False, True),
    "swap": (1024, "md", True, False, False, True),
    "stock": (256, "md", False, False, False, False),
    "change": (256, "md", False, False, False, True),
    "initial": (256, "md", False, True, False, True),
    "worker": (256, "md", False, False, True, True),
}


def snapshot(f):
    items = [
        o for o in f.dump() if o["type"].split(":")[-1] in ("Node", "Link", "Port")
    ]
    names = {
        o["id"]: o["info"]["props"]["node.name"]
        for o in items
        if o["type"].endswith(":Node")
    }
    return [
        o
        for o in items
        if o["type"].endswith(":Link")
        or names.get(o["info"]["props"].get("node.id", o["id"]))
        in {*paths.values(), *f.names, getattr(f, "name", "")}
    ]


def probe(f, key):
    # Comparison.probe selects file input even for a gain-only worker.
    if isinstance(f, Comparison):
        return f.probe(key, key == "generator", 5)
    assert f.voice
    return live.Live.probe(f, key, key == "generator", 5)


def run(case):
    n, order, swap, initial, worker, journal = cases[case]
    folder = base / case
    folder.mkdir()
    live.out = base
    build = (base / "build").resolve() if journal else None
    seed = 0x44550000 + n + 1
    with ExitStack() as stack:
        if worker:
            f = Comparison(stack, n, False, audit_cycles=True, private_build=build)
            f.setup()
        else:
            f = Lab(
                stack,
                n,
                private_build=build,
                audit_cycles=True,
                initial_256=initial,
                swap_sources=swap,
            )
            f.names = {}
            f.events = []
            f.voice = True
            f.p = None
            assert not f.links()
        assert f.env["PIPEWIRE_REMOTE"] == REMOTE and f.env["XDG_RUNTIME_DIR"] == f.root
        f.env["SHOAL_D5_IDENTITY"] = str(f.root / "identity")
        (f.root / "identity").write_bytes(signal(seed, 0, 240000).tobytes())
        receivers = (
            []
            if case == "minimal"
            else ["direct"] if case == "single" else ["direct", "witness"]
        )
        for key in ["generator"] + receivers + list(order):
            p = probe(f, key)
            f.names[key] = p.pid
        meta = dict(
            case=case,
            seed=seed,
            quantum=n,
            order=order,
            worker=worker,
            xruns_before=f.xruns(),
            snapshots=[],
        )

        def checkpoint(frames):
            with (f.root / "generator").open("rb", buffering=0) as file:
                deadline = time.monotonic() + 5
                while True:
                    file.seek(0)
                    done, failed = struct.unpack("=II", file.read(8))
                    assert not failed and time.monotonic() < deadline
                    if done:
                        assert file.seek(32) == 32
                        assert file.read(4) == struct.pack("=f", 0.625)
                    if done * n >= frames:
                        break
                    time.sleep(0.002)
            meta["snapshots"].append(snapshot(f))

        def link(*args):
            start = time.monotonic_ns()
            f.run("pw-link", "-r", REMOTE, *args)
            f.events.append([start, time.monotonic_ns(), *args])

        src = "generator:lane-0"
        out = f.pin("outputs") if worker else src
        try:
            if worker:
                link(src, f.pin("inputs"))
            if "direct" in receivers:
                link(out, "direct:lane-0")
            if "witness" in receivers:
                link(src, "witness:lane-0")
            if receivers:
                checkpoint(24000)
            for k in order:
                link(out, paths[k] + ":input_FL")
                link(paths[k] + ":capture_FL", k + ":lane-0")
                if case == "roles" and k == "d":
                    checkpoint(48000)
            if case == "minimal":
                checkpoint(FRAMES + n)
                return
            checkpoint(96000)
            for k in reversed(order):
                link("-d", paths[k] + ":capture_FL", k + ":lane-0")
                link("-d", out, paths[k] + ":input_FL")
                if case == "roles" and k == "m":
                    checkpoint(120000)
            checkpoint(FRAMES + n)
        finally:
            meta["xruns_after"] = f.xruns()
            if journal:
                meta["journal"] = {}
                for unit in ("policy", "schedule", "monitor"):
                    data = (f.root / f"{f.server.pid}.{unit}").read_bytes()
                    rows = [x for x in struct.iter_unpack("=8Q", data) if x[0]]
                    meta["journal"][unit] = rows
                    print(unit, len(rows))
            capture(f, folder, meta)
        if worker:
            f.stop()


if __name__ == "__main__":
    run(sys.argv[1])
    score = assess(base / sys.argv[1])
    print(json.dumps(score))
    assert score["verdict"] == "passed", score["verdict"]
