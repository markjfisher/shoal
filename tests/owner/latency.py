"""One delayed digital return and cancellation on the private PipeWire fixture."""
import json
import socket
import subprocess
import time
from contextlib import ExitStack

from repatch import Repatch
from lab import by


def setup(doc, plan):
    inlet = plan["inputs"][0]["port"]
    outlet = plan["outputs"][0]["port"]
    key = plan["id"]
    graph = dict(
        id=key, inputs=[inlet], outputs=[inlet], nodes=[],
        cables=[{"from": [key, 0], "to": [key, 0], "weight": 1}],
        timing=[{"delay": [{"mixer": outlet["id"]}, [inlet["id"], 0], 333]}],
    )
    doc.update(schema=5, chains=[dict(rack=key, processors=[], network=graph)])


with ExitStack() as stack:
    f = Repatch(stack, setup)
    rows = f.dump()
    node = next(k for k, v in by(rows, "Node").items() if f.rack in str(v))
    saved = f.session.read_bytes()

    def counters():
        native = f.wait(lambda s: s["muted_workers"][0]["native"] is not None)["muted_workers"][0]["native"]
        return native["peak_render_ns"], native["late"], native["progress"]["xruns"]

    before = counters()

    def pin(direction):
        for k, v in by(rows, "Port").items():
            p = v["props"]
            if int(p["node.id"]) == node and p["port.direction"] == direction:
                return str(k), str(p["object.serial"])
        raise AssertionError(direction)

    def probe():
        with socket.socket(socket.AF_UNIX) as sock:
            sock.connect(str(f.socket))
            sock.setblocking(False)
            return subprocess.Popen(
                ["target/studio-kit/shoal-ladspa", "measure", *pin("in"), *pin("out")],
                env=f.env, stdin=sock, stdout=subprocess.PIPE,
            )

    def pending(active):
        for _ in range(60):
            if ("shoal.measure." in str(f.dump())) == active:
                return
            time.sleep(0.05)
        raise AssertionError("Probe client lifetime")

    with probe() as child:
        data, _ = child.communicate(timeout=12)
        print(data)
        assert child.returncode == 0
        assert abs(json.loads(data)["frames"] - 333) <= 1
    pending(False)
    with probe() as child:
        pending(True)
        child.kill()
    pending(False)
    time.sleep(0.5)
    w = f.wait()["muted_workers"][0]
    assert w["pid"] == f.pid and w["state"] == "bound"
    assert w["native"]["timing"]["outputs"] == [{"known": 333}]
    print("Peak ns, late, xruns", before, counters())
    assert saved == f.session.read_bytes()
    f.stop()
    print("PASS compensated loop and probe cancellation")
