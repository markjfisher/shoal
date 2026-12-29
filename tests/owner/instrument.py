"""Private server only. Exercise the staged worker with a local Surge XT install."""

from repatch import ExitStack, Repatch, REMOTE, studio, deepcopy
import subprocess, hashlib, json, os, tempfile, time
from pathlib import Path

bundle = Path("/usr/lib/vst3/Surge XT.vst3")
h = hashlib.sha256()
for p in sorted(bundle.rglob("*")):
    if p.is_file():
        h.update(
            str(p.relative_to(bundle)).encode()
            + b"\0"
            + hashlib.sha256(p.read_bytes()).hexdigest().encode()
        )
with tempfile.TemporaryDirectory() as home:
    (plugin,) = json.loads(
        subprocess.check_output(
            ["target/studio-kit/shoal-ladspa", "probe", bundle, h.hexdigest()],
            env={"HOME": home, "PATH": os.environ["PATH"]},
        )
    )
assert plugin["lv2"]["midi"]


def setup(doc, plan):
    rid = plan["id"]
    plan.update(deepcopy(studio["racks"][1]["plan"]))
    plan["id"] = rid
    for o in plan["outputs"]:
        o["mute"] = False
    mid = "d1000000-0000-4000-8000-000000000012"
    plan["midi"] = dict(
        input=dict(id=mid, label="MIDI In", channel=None),
        output=None,
        instrument=True,
        listen=1,
        send=2,
        transpose=12,
    )
    pid = "d1000000-0000-4000-8000-000000000017"
    ports = [i["port"] for i in plan["inputs"]]
    proc = dict(
        id=pid,
        plugin=plugin,
        inputs=[],
        outputs=[],
        controls={
            pin["key"]: p["default"]
            for pin, p in zip(plugin["lv2"]["pins"], plugin["ports"])
            if p["input"] and not p["audio"]
        },
    )
    graph = dict(
        id=rid,
        inputs=ports,
        outputs=ports,
        nodes=[dict(id=pid, name="Surge XT", kind="plugin")],
        cables=[{"from": [pid, i], "to": [rid, i], "weight": 1} for i in range(2)],
    )
    global chain
    chain = dict(rack=rid, processors=[proc], network=graph)
    doc.update(
        schema=6,
        chains=[
            dict(rack=rid, processors=[], network=dict(graph, nodes=[], cables=[]))
        ],
    )
    doc["nodes"].append(
        dict(
            key="player",
            position=None,
            selector=dict(
                application=dict(
                    id="org.shoal.miditest",
                    stream="EventSource",
                    **{"class": "Stream/Output/Midi"}
                )
            ),
        )
    )
    doc["routes"] = [
        dict(
            key="keys",
            paused=None,
            output=dict(node="player", port="output_1", media="midi", channel=None),
            input=dict(
                node=rid,
                port="port-" + mid.replace("-", ""),
                channel=None,
                media="midi",
            ),
        )
    ]


with ExitStack() as stack:
    f = Repatch(stack, setup, vst3=bundle.parent)
    import socket

    f.wait(
        lambda s: (
            s["muted_workers"][0]["native"].get("received")
            if s["muted_workers"][0]["native"]
            else False
        )
    )
    # Use the same framed edit as the GUI. Large descriptors exceed a shell argument.
    req = dict(
        version=1,
        session="studio",
        remote=str(f.socket),
        op="rack-plugin",
        edit=True,
        release=False,
        expect=f.call("rack-preview")["expect"],
        argument=json.dumps(dict(modular=dict(chain=chain, unity=False))),
    )
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.settimeout(6)
        sock.connect(
            str(next((Path(f.env["XDG_RUNTIME_DIR"]) / "shoal").glob("*.sock")))
        )
        sock.sendall(json.dumps(req).encode() + b"\n")
        reply = json.loads(sock.makefile("rb").readline())
        assert reply["code"] == 0, str(reply)[:500]
    assert json.loads(f.session.read_bytes())["chains"][0]["processors"][0]["state"]
    path = f.root / "note.mid"
    path.write_bytes(
        bytes.fromhex(
            "4d546864 00000006 0000 0001 0060 4d54726b 0000000e 8140903060 8300803000 8300ff2f00"
        )
    )
    probe = f.root / "probe"
    f.run(
        "cc",
        "tests/d5/probe.c",
        "-o",
        probe,
        *f.run("pkg-config", "--cflags", "--libs", "libpipewire-0.3").split()
    )
    f.start(probe, str(f.server.pid), "0", "1024", "1", "1500", "0", "receiver")
    time.sleep(0.2)
    pin = next(
        x.strip()
        for x in f.run("pw-link", "-r", REMOTE, "-o").splitlines()
        if f.rack in x
    )
    f.run("pw-link", "-r", REMOTE, pin, "receiver:lane-0")
    f.start(
        "pw-midiplay",
        "-R",
        REMOTE,
        "--target",
        "0",
        "-P",
        "{ application.id = org.shoal.miditest media.name = EventSource }",
        path,
    )
    levels = []
    for i in range(13):
        time.sleep(0.32)
        s = f.wait()
        w = s["muted_workers"][0]
        assert w["pid"] == f.pid and w["state"] == "bound"
        levels.append(min(o["peak"] for o in w["native"]["meters"]["outputs"]))
    assert levels[0] == 0 and max(levels) > 0.001 and levels[-1] < 0.0001, levels
    print("PASS Surge XT stereo and note release", max(levels))
    f.stop()
