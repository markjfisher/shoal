"""Retired registry binds, uninterrupted canvas, and genuine private server loss."""

import json
import os
from pathlib import Path
import signal
import subprocess as sp
import sys
import time
import threading
import select

assert __debug__ and os.environ["SHOAL_INSTALLED_TEST"]
sys.path.insert(0, "tests/owner")
from check import Preview, ExitStack, REMOTE

cli = Path(sys.argv[1]).absolute()
with ExitStack() as stack:
    f = Preview(stack)
    f.env.update(SHOAL_D5_PRIVATE=f"{f.socket}:{f.server.pid}")
    (f.root / "shoal/config.toml").write_text(
        '[session]\ndefault="studio.json"\n[service]\nrestore_routes=false\n'
    )

    def run(*args):
        return sp.check_output([cli, *args], env=f.env, cwd=f.root, timeout=40)

    def status():
        return json.loads(run("status", "--json"))

    def cleanup():
        if status()["service"] != "stopped":
            run("emergency-stop")

    run("start")
    stack.callback(cleanup)
    service = status()["runtime"]["pid"]

    # Queue both the announcement and removal before the private observer
    # can issue a bind. No graph participants or audio sources are required.
    def retire():
        os.kill(service, signal.SIGSTOP)
        try:
            for _ in range(3):
                f.run("pw-cli", "-r", REMOTE, "info", "0")
        finally:
            os.kill(service, signal.SIGCONT)

    retire()
    time.sleep(0.3)
    s = status()
    assert s["phase"] == "Live", s["phase"]
    print("PASS transient clients before activation")
    canvas = f.start(*f.base, "canvas", "--json")
    assert select.select([canvas.stdout], [], [], 5)[0]
    initial = json.loads(canvas.stdout.readline())
    assert initial["instance"] == s["instance"]
    # Keep reading while multiple generations are authorized in one pass.

    frames = [initial]
    reader = threading.Thread(
        target=lambda: frames.extend(json.loads(line) for line in canvas.stdout),
        daemon=True,
    )
    reader.start()
    run("restore")
    before = f.wait(
        lambda v: len(v["links"]) == 41
        and all(w["render_permitted"] and w["callbacks"] for w in v["muted_workers"])
    )
    links = f.links()
    retire()
    time.sleep(0.3)
    after = status()
    assert after["phase"] == "Live" and after["instance"] == before["instance"]
    assert f.links() == links
    assert len(after["muted_workers"]) == 5
    for a, b in zip(before["muted_workers"], after["muted_workers"], strict=True):
        assert a["pid"] == b["pid"] and b["callbacks"] > a["callbacks"]
        assert b["render_permitted"] and not b["fault"]
    master = next(w for w in after["muted_workers"] if w["name"] == "Master")
    f.edit("rack-stop", master["id"], "--release")
    f.wait(lambda v: len(v["links"]) == 37)
    f.edit("rack-restart", master["id"])
    recovered = f.wait(
        lambda v: len(v["links"]) == 41
        and all(w["render_permitted"] for w in v["muted_workers"])
    )
    for a, b in zip(after["muted_workers"], recovered["muted_workers"], strict=True):
        assert (a["pid"] != b["pid"]) == (a["id"] == master["id"])
    limit = time.monotonic() + 3
    while frames[-1].get("sequence", 0) < recovered["sequence"]:
        assert time.monotonic() < limit and canvas.poll() is None
        time.sleep(0.01)
    assert canvas.poll() is None and reader.is_alive()
    assert frames[-1]["sequence"] >= before["sequence"]
    assert all(b["sequence"] == a["sequence"] + 1 for a, b in zip(frames, frames[1:]))
    print(
        "PASS live retirement, five advancing workers, unchanged links, Master restart, consecutive canvas"
    )
    canvas.terminate()
    canvas.wait(3)
    reader.join(3)
    f.server.terminate()
    f.server.wait(4)
    limit = time.monotonic() + 8
    while True:
        lost = status()
        if "Disconnected" in lost["phase"] and all(
            w["restart_required"] and not w["render_permitted"]
            for w in lost["muted_workers"]
        ):
            break
        assert time.monotonic() < limit, lost["phase"]
    assert f.call("rack-preview", allow=(2,))["code"] == 2
    only = f.call("rack-preview", "--release")["expect"]
    f.edit("stop", "--release", expect=s["expect"], allow=(3,))
    f.edit("stop", expect=only, allow=(3,))
    assert b"interrupted" in run("stop")
    assert status()["service"] == "stopped"
    assert f.session.with_suffix(".running").exists()
    holds = f.session.with_suffix(".holds")
    assert not holds.exists() or not json.loads(holds.read_text())[1]
    print(
        "PASS actual server loss, inhibition, disconnected stop, recovery marker retained"
    )
