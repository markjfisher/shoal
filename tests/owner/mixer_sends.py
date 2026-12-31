"""Signed send levels and restart with a private production engine and test tone."""

from repatch import ExitStack, Repatch, REMOTE
import hashlib
import json
import time
import uuid


def setup(doc, plan):
    rid = plan["id"]
    source = plan["inputs"][0]
    source["gain_db"] = 0
    ports = [
        dict(id=str(uuid.uuid4()), label=name, channel=None) for name in ("A", "B")
    ]
    plan.update(returns=[dict(port=p, gain_db=0) for p in ports], stages=[])
    plan["outputs"][0].update(
        trim_db=0,
        sends=[dict(source=ports[0]["id"], coefficient=0.5)],
        dry_input=source["port"]["id"],
    )
    graph = dict(
        id=rid,
        inputs=[source["port"]],
        outputs=ports,
        nodes=[],
        cables=[{"from": [rid, 0], "to": [rid, i], "weight": 1} for i in range(2)],
    )
    doc.update(schema=8, chains=[dict(rack=rid, processors=[], network=graph)])


with ExitStack() as stack:
    f = Repatch(stack, setup)
    probe = f.root / "probe"
    f.run(
        "cc",
        "tests/d5/probe.c",
        "-o",
        probe,
        *f.run("pkg-config", "--cflags", "--libs", "libpipewire-0.3").split()
    )
    for name, source in [("tone", "1"), ("receiver", "0"), ("keepalive", "0")]:
        f.start(probe, str(f.server.pid), source, "1024", "1", "5000", "0", name)

    f.wait(
        lambda _: "tone:lane-0" in f.run("pw-link", "-r", REMOTE, "-o")
        and "keepalive:lane-0" in f.run("pw-link", "-r", REMOTE, "-i")
    )
    f.run("pw-link", "-r", REMOTE, "tone:lane-0", "keepalive:lane-0")

    def connect():
        def pin(direction):
            return next(
                l.strip()
                for l in f.run("pw-link", "-r", REMOTE, direction).splitlines()
                if f.rack in l
            )

        f.wait(
            lambda _: "tone:lane-0" in f.run("pw-link", "-r", REMOTE, "-o")
            and "receiver:lane-0" in f.run("pw-link", "-r", REMOTE, "-i")
        )
        f.run("pw-link", "-r", REMOTE, "tone:lane-0", pin("-i"))
        f.run("pw-link", "-r", REMOTE, pin("-o"), "receiver:lane-0")

    def check(expected):
        time.sleep(0.4)
        w = f.wait()["muted_workers"][0]
        assert w["pid"] == f.pid and w["state"] == "bound", w["fault"]
        m = w["native"]["meters"]
        assert m["inputs"][0]["peak"] > 0.001, m
        peak = m["outputs"][0]["peak"]
        assert abs(peak - expected * m["inputs"][0]["peak"]) < 1e-5, m
        print("PASS input and mixed peaks", m["inputs"][0]["peak"], peak)

    def plan():
        return json.loads(f.session.read_bytes())["racks"][0]["plan"]

    out = plan()["outputs"][0]
    b = plan()["returns"][1]["port"]["id"]

    def route(extra):
        arg = json.dumps(
            dict(
                rack=f.rack,
                outputs=[
                    dict(
                        output=out["port"]["id"],
                        sends=out["sends"] + extra,
                        dry_input=out["dry_input"],
                    )
                ],
            )
        )
        f.edit("rack-map", arg, expect=f.call("rack-map-preview", arg)["expect"])

    connect()
    check(0.5)
    route([dict(source=b, coefficient=-0.5)])
    check(0)
    f.edit(
        "rack-commit",
        json.dumps(
            dict(
                address=dict(
                    rack=f.rack, processor=out["port"]["id"], key=dict(send=b)
                ),
                values=[0.25],
            )
        ),
    )
    check(0.75)
    saved = plan()
    assert saved["outputs"][0]["sends"][1]["coefficient"] == 0.25
    f.stop()
    f.p = f.start(
        *f.base,
        "serve-live",
        str(f.server.pid),
        hashlib.sha256(f.session.read_bytes()).hexdigest()
    )
    f.wait(lambda s: not s["studio"]["scanning"], timeout=15)
    f.edit("activate")
    f.pid = f.wait(lambda s: s["muted_workers"][0]["state"] == "bound")[
        "muted_workers"
    ][0]["pid"]
    assert plan() == saved
    connect()
    check(0.75)
    route([])
    check(0.5)
    assert plan()["outputs"][0] == out
    f.stop()
