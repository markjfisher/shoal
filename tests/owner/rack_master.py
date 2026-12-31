"""Four live audio outputs on private PipeWire. Run after scripts/package-studio."""

from repatch import ExitStack, Repatch, REMOTE, deepcopy
import hashlib
import json
import time
import uuid


def setup(doc, plan):
    source = plan["inputs"][0]
    source["gain_db"] = 0
    first = plan["outputs"][0]
    first.update(trim_db=0, sends=[dict(source=source["port"]["id"], coefficient=1)],
                 dry_input=source["port"]["id"])
    for i in range(1, 4):
        out = deepcopy(first)
        out["port"].update(id=str(uuid.uuid4()), label=f"Out {i}", channel=f"AUX{i}")
        plan["outputs"].append(out)
    plan["outputs"][1].update(trim_db=-6)
    plan["outputs"][1]["sends"][0]["coefficient"] = -1
    plan["outputs"][2].update(trim_db=-24, bypass=True)
    plan["outputs"][3].update(mute=True)


with ExitStack() as stack:
    f = Repatch(stack, setup)
    probe = f.root / "probe"
    f.run("cc", "tests/d5/probe.c", "-o", probe,
          *f.run("pkg-config", "--cflags", "--libs", "libpipewire-0.3").split())
    for name, source, lanes in [("tone", "1", "1"), ("receiver", "0", "4"), ("keepalive", "0", "1")]:
        f.start(probe, str(f.server.pid), source, "1024", lanes, "2000", "0", name)

    def pins(direction):
        return f.run("pw-link", "-r", REMOTE, direction).splitlines()

    def link(a, b):
        f.run("pw-link", "-r", REMOTE, a, b)

    f.wait(lambda _: "tone:lane-0" in pins("-o") and "receiver:lane-3" in pins("-i")
           and "keepalive:lane-0" in pins("-i"))
    link("tone:lane-0", "keepalive:lane-0")

    def connect():
        link("tone:lane-0", next(p.strip() for p in pins("-i") if f.rack in p))
        for i, port in enumerate(p for p in pins("-o") if f.rack in p):
            link(port.strip(), f"receiver:lane-{i}")

    def plan():
        return json.loads(f.session.read_bytes())["racks"][0]["plan"]

    strips = plan()["outputs"]

    def check(gain, left=1):
        time.sleep(0.4)
        w = f.wait()["muted_workers"][0]
        assert w["pid"] == f.pid and w["state"] == "bound", w["fault"]
        m = w["native"]["meters"]
        signal = m["inputs"][0]["peak"]
        assert signal > 0.001, m
        for out, strip, level in zip(m["outputs"], strips, [left, 10**-0.3, 1, 1], strict=True):
            if strip["mute"]:
                level = 0
            assert abs(out["peak"] - signal * level * gain) < 1e-5, m
        assert plan()["outputs"] == strips
        print("PASS", f.pid, [o["peak"] for o in m["outputs"]])

    def master(key, value):
        address = dict(rack=f.rack, processor=f.rack, key=key)
        f.edit("rack-commit", json.dumps(dict(address=address, values=[value])))

    connect()
    check(1)
    # Preview an output trim on a live worker without touching the saved mix.
    address = dict(rack=f.rack, processor=strips[0]["port"]["id"], key="trim")
    before = f.session.read_bytes()
    ticket = f.call("rack-preview")["expect"]
    preview = f.start(*f.base, "rack-adjust", json.dumps(dict(address=address, values=[-6])),
                      "--edit", "--expect", ticket, "--json")
    assert json.loads(preview.stdout.readline())["code"] == 0
    check(1, 10**-0.3)
    assert f.session.read_bytes() == before
    f.edit("rack-commit", json.dumps(dict(address=address, values=[-9], continuation=ticket)))
    strips[0]["trim_db"] = -9
    check(1, 10**-0.45)
    f.edit("rack-commit", json.dumps(dict(address=address, values=[0])))
    strips[0]["trim_db"] = 0
    check(1)
    master("trim", -12)
    check(10**-0.6)
    # Direct Mixer switches use the individual port even on a four-output rack.
    last = strips[3]
    for muted in (False, True):
        address = dict(rack=f.rack, processor=last["port"]["id"], key="mute")
        f.edit("rack-commit", json.dumps(dict(address=address, values=[muted])))
        last["mute"] = muted
        check(10**-0.6)
    master("mute", True)
    check(0)
    f.stop()
    f.p = f.start(*f.base, "serve-live", str(f.server.pid),
                  hashlib.sha256(f.session.read_bytes()).hexdigest())
    f.wait(lambda s: not s["studio"]["scanning"], timeout=15)
    f.edit("activate")
    f.pid = f.wait(lambda s: s["muted_workers"][0]["state"] == "bound")["muted_workers"][0]["pid"]
    connect()
    check(0)
    master("mute", False)
    check(10**-0.6)
    master("trim", 0)
    check(1)
    assert "master" not in plan()
    f.stop()
