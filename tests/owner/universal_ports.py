"""Schema 8 worker widths and undo on private PipeWire only."""

from repatch import ExitStack, Repatch, REMOTE, deepcopy
from pathlib import Path
import os
import signal
import shutil
import tempfile
import json
import time
import uuid


def port(i):
    return dict(id=str(uuid.UUID(int=i)), label=f"Port {i}", channel=None)


def setup(doc, plan):
    plan.update(
        inputs=[],
        outputs=[],
        returns=[],
        stages=[],
        midi=dict(
            input=port(11),
            output=port(12),
            instrument=False,
            listen=1,
            send=2,
            transpose=12,
        ),
    )
    graph = dict(id=plan["id"], inputs=[], outputs=[], nodes=[], cables=[])
    doc.update(schema=8, chains=[dict(rack=plan["id"], processors=[], network=graph)])


def check(f, ni, no):
    def ready(s):
        w = s["muted_workers"][0]
        assert not w["fault"], w["fault"]
        return w["state"] == "bound" and (w["native"] or {}).get("received")

    w = f.wait(ready)["muted_workers"][0]
    for direction, count in (("-i", ni), ("-o", no)):
        ports = f.run("pw-link", "-r", REMOTE, direction).splitlines()
        assert sum(f.rack in p for p in ports) == count, ports
    return w["pid"]


def pair(doc, plan):
    setup(doc, plan)
    rid = port(400)["id"]
    doc["nodes"].append(dict(key=rid, position=None, selector=dict(rack=dict(id=rid))))
    doc["racks"].append(
        dict(
            name="Witness",
            plan=dict(
                id=rid,
                inputs=[dict(port=port(401), gain_db=0)],
                returns=[dict(port=port(402), gain_db=0)],
                stages=[],
                outputs=[
                    dict(
                        port=port(403),
                        mute=False,
                        bypass=False,
                        dry_input=None,
                        trim_db=0,
                        sends=[dict(source=port(402)["id"], coefficient=1)],
                    )
                ],
            ),
        )
    )
    graph = dict(
        id=rid,
        inputs=[port(401)],
        outputs=[port(402)],
        nodes=[],
        cables=[{"from": [rid, 0], "to": [rid, 0], "weight": 1}],
    )
    doc["chains"].append(dict(rack=rid, processors=[], network=graph))


with ExitStack() as stack:
    f = Repatch(stack, pair)
    witness = f.wait(lambda s: s["muted_workers"][1]["state"] == "bound")[
        "muted_workers"
    ][1]
    probe = f.root / "probe"
    f.run(
        "cc",
        "tests/d5/probe.c",
        "-o",
        probe,
        *f.run("pkg-config", "--cflags", "--libs", "libpipewire-0.3").split(),
    )
    for name, source in [("tone", "1"), ("receiver", "0")]:
        f.start(probe, str(f.server.pid), source, "1024", "1", "5000", "0", name)
    time.sleep(0.25)

    def endpoint(direction):
        return next(
            l.strip()
            for l in f.run("pw-link", "-r", REMOTE, direction).splitlines()
            if witness["id"] in l
        )

    f.run("pw-link", "-r", REMOTE, "tone:lane-0", endpoint("-i"))
    f.run("pw-link", "-r", REMOTE, endpoint("-o"), "receiver:lane-0")

    def audible(s):
        w = s["muted_workers"][1]
        assert w["pid"] == witness["pid"] and w["state"] == "bound"
        return (
            w["native"]
            and w["native"]["meters"]
            and w["native"]["meters"]["outputs"][0]["peak"] > 0.001
        )

    f.wait(audible)
    original = json.loads(f.session.read_bytes())["racks"][0]
    assert check(f, 1, 1) == f.pid

    def change(value, ni, no):
        t = time.monotonic()
        arg = json.dumps(value) if isinstance(value, dict) else value
        f.edit("rack-edit", arg, "--release")
        pid = check(f, ni, no)
        f.wait(audible)
        print(
            f"PASS {ni} in {no} out, {len(arg)} B, {(time.monotonic()-t)*1000:.1f} ms to bound"
        )
        return pid

    d = deepcopy(original)
    r = d["plan"]
    r["inputs"] = [dict(port=port(100 + i), gain_db=0) for i in range(6)]
    r["returns"] = [dict(port=port(200 + i), gain_db=0) for i in range(3)]
    pid = change(d, 7, 1)
    r["returns"].reverse()
    assert change(d, 7, 1) == pid
    r["outputs"] = [
        dict(
            port=port(300 + i),
            sends=[dict(source=port(200 + i)["id"], coefficient=1)],
            trim_db=0,
            mute=True,
            dry_input=None,
            bypass=False,
        )
        for i in range(2)
    ]
    change(d, 7, 3)
    r["midi"] = None
    r["inputs"] = r["inputs"][:1]
    change(d, 1, 2)
    r["outputs"] = []
    change(d, 1, 0)
    change("undo:" + f.rack, 1, 2)
    r["inputs"] = []
    r["outputs"] = [
        dict(
            port=port(888), sends=[], trim_db=0, mute=True, dry_input=None, bypass=False
        )
    ]
    change(d, 0, 1)
    r["outputs"] = []
    f.edit("rack-edit", json.dumps(d), "--release")
    f.wait(lambda s: s["muted_workers"][0]["state"] == "stopped")
    time.sleep(0.3)
    assert f.wait()["muted_workers"][0]["state"] == "stopped"
    pid = change(original, 1, 1)
    # Signal only our private child, keeping its pidfd across the checks.
    fd = os.pidfd_open(pid)
    try:
        assert Path(f"/proc/{pid}/exe").samefile("target/studio-kit/shoal-ladspa")
        assert f"PPid:\t{f.p.pid}\n" in Path(f"/proc/{pid}/status").read_text()
        signal.pidfd_send_signal(fd, signal.SIGKILL)
    finally:
        os.close(fd)
    f.wait(lambda s: s["muted_workers"][0]["restart_required"])
    f.wait(audible)
    print("PASS local worker loss held, unrelated worker remains bound and metering")
    f.edit("rack-restart", f.rack)
    assert check(f, 1, 1) != pid
    f.stop()


# Inject a missing executable after activation, only in a disposable kit.
with ExitStack() as stack:
    kit = Path(stack.enter_context(tempfile.TemporaryDirectory())) / "private-kit"
    shutil.copytree("target/studio-kit", kit)
    f = Repatch(stack, setup, kit=kit)
    check(f, 1, 1)
    before = json.loads(f.session.read_bytes())
    d = deepcopy(before["racks"][0])
    d["plan"]["inputs"].append(dict(port=port(999), gain_db=0))
    (kit / "shoal-ladspa").unlink()
    f.edit("rack-edit", json.dumps(d), "--release")
    f.wait(
        lambda s: s["muted_workers"][0]["fault"]
        and json.loads(f.session.read_bytes())["revision"] >= before["revision"] + 2
    )
    after = json.loads(f.session.read_bytes())
    for key in ("racks", "chains", "routes"):
        assert after[key] == before[key], key
    print("PASS replacement failure restores previous definition and graph")
    f.stop()
