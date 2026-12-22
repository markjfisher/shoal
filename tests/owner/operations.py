"""No production paths. Simulate the previous owner with a disposable feed."""

from check import Preview, ExitStack
from pathlib import Path
import sys, json, hashlib, time, subprocess as sp
from boundaries import defaults
import runpy


def ready(f):
    if "live_studio" not in f.wait():
        f.edit("owner-arm")
    return f.wait(
        lambda s: all(
            w["render_permitted"] and w["applied_sequence"] == w["requested_sequence"]
            for w in s["muted_workers"]
        )
    )


def no_workers(f, pids):
    deadline = time.monotonic() + 5
    while f.links() != f.original or any(Path(f"/proc/{p}").exists() for p in pids):
        assert time.monotonic() < deadline, (pids, f.links(), f.original)
        time.sleep(0.01)


def handover_policy(f):
    # The self process and a fixture node are deterministic blockers.
    empty = f.policy.read_bytes()
    sha = hashlib.sha256(f.session.read_bytes()).hexdigest()
    for invalid in [None, b"{}", b'{"block_nodes":[],"block_processes":[],"typo":[]}']:
        if invalid is None:
            f.policy.unlink()
        else:
            f.policy.write_bytes(invalid)
        result = sp.run(
            [*f.base, "serve-owner", str(f.server.pid), sha],
            env=f.env | dict(SHOAL_D5_PRIVATE=f"{f.socket}:{f.server.pid}"),
            capture_output=True,
            timeout=4,
        )
        assert result.returncode and b"handover.json" in result.stdout, result
        assert f.links() == f.original
    print("missing, incomplete and misspelled policies refused")
    for processes, nodes in [(["shoal"], []), ([], ["games_sink"])]:
        rule = dict(block_processes=processes, block_nodes=nodes)
        f.policy.write_text(json.dumps(rule))
        f.launch()
        f.policy.write_bytes(empty)
        s = f.wait()
        assert s["owner_preview"]["handover"] == rule
        assert s["service"] == "inactive" and not s["owner_preview"]["armed"]
        assert all(w["pid"] is None for w in s["muted_workers"])
        f.edit("activate", allow=(2,))
        assert f.links() == f.original
        f.shutdown()
    f.launch()
    f.stage()
    f.shutdown()
    print("custom process and node guards, startup snapshot and empty policy passed")


def exercise(f):
    base = defaults(f.dump())
    prior = ("app4:monitor_FL", "app0:input_FL")
    f.link(*prior)
    assert len(f.links()) == len(f.original) + 1
    f.link("-d", *prior)
    f.launch()
    f.stage()
    handover(f, base, prior)


def refusals(f):
    f.launch(True)
    sha = hashlib.sha256(f.session.read_bytes()).hexdigest()
    for pid in [f.server.pid + 1, f.server.pid]:
        r = sp.run(
            [*f.base, "serve-owner", str(pid), sha],
            env=f.env | dict(SHOAL_D5_PRIVATE=f"{f.socket}:{pid}"),
            capture_output=True,
            timeout=4,
        )
        assert r.returncode and f.links() == f.original
        print("peer or duplicate refused", r.stdout.decode()[:100])
    size = len(f.wait()["nodes"])
    f.cmd("c")
    f.wait(lambda s: len(s["nodes"]) == size + 1)
    f.edit("activate", allow=(2,))
    f.cmd("C")
    f.wait(lambda s: len(s["nodes"]) == size)
    f.stage()
    edge = ("master_sink:monitor_FL", "games_sink:playback_FL")
    f.link(*edge)
    f.wait(lambda s: len(s["links"]) == 42)
    f.edit("owner-arm", allow=(2,))
    assert all(w["safety_mute"] for w in f.wait()["muted_workers"])
    f.link("-d", *edge)
    f.wait(lambda s: len(s["links"]) == 41)
    assert any(r["paused"] for r in json.loads(f.session.read_text())["routes"])
    f.edit("owner-arm", allow=(2,))
    print("unsafe cycle paused even after removal")
    f.shutdown()


def inhibited(f):
    end = time.monotonic() + 2
    while True:
        t = f.call("status", allow=(0, 1, 4))
        if not t["owner_preview"]["armed"] or time.monotonic() > end:
            print(
                "state",
                t["owner_preview"],
                t["phase"],
                t["fault"],
                [(w["state"], w["pid"]) for w in t["muted_workers"]],
            )
            assert not t["owner_preview"]["armed"]
            return t
        time.sleep(0.01)


def handover(f, base, prior):
    s = ready(f)
    old = [w["pid"] for w in s["muted_workers"]]
    f.shutdown()
    no_workers(f, old)
    f.launch()
    f.stage()
    s = ready(f)
    assert not set(old) & {w["pid"] for w in s["muted_workers"]}
    f.cmd("?")
    t = inhibited(f)
    f.cmd("!")
    assert not f.wait()["owner_preview"]["armed"]
    print("capture identity loss, returned inhibited", t.get("fault"))
    f.shutdown()
    f.link(*prior)
    assert len(f.links()) == len(f.original) + 1 and defaults(f.dump()) == base
    print("previous owner restored, defaults unchanged", base)


def emergency(f):
    f.launch()
    f.stage()
    s = ready(f)
    runpy.run_path("scripts/owner-preview")["emergency"](f.p.pid, f.socket)
    assert f.p.wait(3) == -9
    no_workers(f, [w["pid"] for w in s["muted_workers"]])
    f.launch()
    assert f.links() == f.original
    print("emergency clean, cold restart inactive")
    f.shutdown()


def divergence(f):
    f.launch()
    size = len(f.wait()["nodes"])
    f.stage()
    s = ready(f)
    f.link("-d", s["routes"][1]["links"][0]["token"]["id"])
    t = f.wait(
        lambda t: t["muted_workers"][0]["restart_required"]
        and len(t["nodes"]) == size + 4
    )
    assert all(
        a["pid"] == b["pid"] and b["render_permitted"]
        for a, b in zip(s["muted_workers"][1:], t["muted_workers"][1:])
    )
    print(t["muted_workers"][0]["fault"])
    assert json.loads(f.session.read_text())["routes"][1]["paused"], t.get("fault")
    print("external break persisted pause")
    f.edit("resume", s["routes"][1]["intent"]["key"])
    f.wait()
    f.edit("rack-restart", s["muted_workers"][0]["id"])
    t = f.wait(lambda t: all(r["state"] == "satisfied" for r in t["routes"]), timeout=5)
    assert t["muted_workers"][0]["safety_mute"]
    t = ready(f)
    assert all(
        a["pid"] == b["pid"]
        for a, b in zip(s["muted_workers"][1:], t["muted_workers"][1:])
    )
    print("explicit restart and arm succeeded")
    f.shutdown()


def held(f):
    """A pause and a worker hold are independent durable recovery decisions."""
    f.launch()
    f.stage()
    s = ready(f)
    route = s["routes"][1]
    f.link("-d", route["links"][0]["token"]["id"])
    f.wait(lambda q: q["routes"][1]["state"] == "paused" and len(q["links"]) == 36)
    f.shutdown()
    f.launch()
    f.edit("activate", allow=(2,))
    f.edit("resume", route["intent"]["key"])
    assert f.links() == f.original
    f.edit("activate")
    t = f.wait(lambda q: len(q["links"]) == 36)
    assert t["muted_workers"][0]["restart_required"]
    assert all(w["safety_mute"] for w in t["muted_workers"])
    f.edit("owner-arm", allow=(2,))
    f.edit("rack-restart", s["muted_workers"][0]["id"])
    t = f.wait(
        lambda q: all(
            r["state"] == "satisfied" and r["links"][0]["state"] == "active"
            for r in q["routes"]
        ),
        timeout=5,
    )
    assert all(w["safety_mute"] for w in t["muted_workers"])
    ready(f)
    print(
        "reopened pause blocked stage, offline resume made no links, explicit restart and arm required"
    )
    f.shutdown()


def missing(f):
    f.env["LADSPA_PATH"] = f.root
    f.launch(missing=True)
    f.edit("activate", allow=(2,))
    assert f.links() == f.original
    print("missing plugins refused")
    f.shutdown()


for key in sys.argv[1:] if __name__ == "__main__" else []:
    with ExitStack() as stack:
        globals()[key](Preview(stack))
