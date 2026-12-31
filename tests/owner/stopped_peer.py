"""A stopped branch must not silence the shared bus. Private production kit only."""

from repatch import ExitStack, Repatch, deepcopy
from c4 import studio, stereo, matrix, voice, port, route, worker
import hashlib
import os
import signal
import time


def setup(doc, plan):
    doc["racks"].extend(deepcopy(studio["racks"][1:]))
    doc["nodes"].extend(n for n in studio["nodes"] if n["key"] in (stereo, matrix))
    doc["routes"] = [
        route("source", port(stereo, "outputs"), port(voice, "inputs")),
        route("monitor", port(voice, "outputs"), port(matrix, "inputs", 2)),
    ]


with ExitStack() as stack:
    f = Repatch(stack, setup)
    f.wait(lambda s: all(w["render_permitted"] for w in s["muted_workers"]))
    saved = f.session.read_bytes()
    for key in (stereo, matrix):
        f.edit("rack-stop", key, "--release")
        f.wait(lambda s: not s["pending"] and not worker(s, key)["pid"])
    f.stop()
    f.p = f.start(*f.base, "serve-live", str(f.server.pid), hashlib.sha256(saved).hexdigest())
    f.wait(lambda s: not s["studio"]["scanning"], timeout=15)
    f.edit("activate")
    s = f.wait(lambda s: worker(s, voice)["state"] == "bound" and not s["pending"]
               and all(r["state"] == "waiting" for r in s["routes"]))
    assert all(not worker(s, key)["pid"] for key in (stereo, matrix))
    f.pid = worker(s, voice)["pid"]
    f.check(stop=False)
    assert worker(f.wait(), voice)["render_permitted"]
    for key in (stereo, matrix):
        f.edit("rack-restart", key)
        f.wait(lambda s: worker(s, key)["render_permitted"] and not s["pending"])
    s = f.wait(lambda s: all(r["state"] == "satisfied" for r in s["routes"]))
    assert worker(s, voice)["pid"] == f.pid
    assert f.session.read_bytes() == saved
    # A failed worker in the same service is still a fault, not an idle peer.
    f.edit("rack-stop", voice, "--release")
    s = f.wait(lambda s: not worker(s, voice)["pid"] and not s["pending"])
    os.kill(worker(s, stereo)["pid"], signal.SIGKILL)
    f.wait(lambda s: worker(s, stereo)["fault"] and not s["pending"])
    f.edit("rack-restart", voice)
    f.bound(voice)
    time.sleep(0.4)
    s = f.wait()
    assert worker(s, voice)["safety_mute"] and worker(s, stereo)["fault"]
    f.stop()
    print("PASS dormant routes, bus audio, automatic reconnection and unchanged session")
