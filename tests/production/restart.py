"""Restart only the private PipeWire fixture under a running production service."""

import json
import os
import socket
import sys
import threading
import time
from contextlib import ExitStack

assert __debug__ and os.environ["SHOAL_INSTALLED_TEST"]
sys.path.insert(0, "tests/owner")
from check import Preview


def interrupt(f):
    f.server.stdin.write(b"~")
    f.server.stdin.flush()
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        s = f.call("status", allow=(0, 1, 4))
        if (
            "Disconnected" in s["phase"]
            and "check pipewire.service" in s["phase"]["Disconnected"]
        ):
            assert not any(w["pid"] for w in s["muted_workers"])
            return
        time.sleep(0.05)
    raise AssertionError(s["phase"])


def watch(f, conn, frames):
    conn.connect(str(next((f.root / "shoal").glob("*.sock"))))
    request = dict(
        version=1, remote=str(f.socket), session="studio", op="canvas", release=False
    )
    conn.sendall(json.dumps(request).encode() + b"\n")
    with conn.makefile("rb") as reader:
        for line in reader:
            s = json.loads(line)
            frames.append(
                (s["sequence"], s["phase"], s["generation"], s["code"], s["expect"])
            )


with ExitStack() as stack:
    f = Preview(stack)
    f.env["LV2_PATH"] = os.path.expanduser("~/audio/plugins/lv2")
    f.launch()
    first = f.stage()
    before = f.session.read_bytes()
    conn = stack.enter_context(socket.socket(socket.AF_UNIX))
    frames = []
    reader = threading.Thread(target=watch, args=(f, conn, frames), daemon=True)
    reader.start()
    f.wait(lambda _: bool(frames))
    interrupt(f)
    f.cmd("!s")
    f.cmd("V")
    waiting = f.wait(
        lambda t: all(w["render_permitted"] for w in t["muted_workers"][2:])
        and all(not w["render_permitted"] for w in t["muted_workers"][:2]),
        timeout=15,
    )
    assert any(r["state"] == "waiting" for r in waiting["routes"])
    f.cmd("W")  # Return capture with a different object ID.
    s = f.wait(
        lambda s: all(r["state"] == "satisfied" for r in s["routes"])
        and all(w["render_permitted"] for w in s["muted_workers"]),
        timeout=15,
    )
    assert first["instance"] == s["instance"] and s["generation"] > first["generation"]
    assert f.session.read_bytes() == before
    # Only the two external monitor links from Preview were not recreated.
    assert len(s["links"]) == len(s["routes"]) == len(first["links"]) - 2
    assert all(len(r["links"]) == 1 for r in s["routes"])
    print("Restored", len(s["links"]), "routes and five racks")
    for a, b in zip(frames, frames[1:]):
        assert b[0] == a[0] + 1 or (b[0] == a[0] and b[4] == a[4])
    assert any("Disconnected" in p for _, p, _, _, _ in frames)
    assert frames[-1][1:3] == ("Live", s["generation"])
    conn.shutdown(socket.SHUT_RDWR)
    reader.join(2)

    _, line, master = s["muted_workers"][:3]
    f.edit("pause", f.doc["routes"][0]["key"])
    f.edit("rack-stop", line["id"], "--release")
    f.wait(lambda t: not t["muted_workers"][1]["pid"] and not t["pending"])
    os.kill(master["pid"], 9)
    f.wait(lambda t: t["muted_workers"][2]["fault"] and not t["pending"])
    paused = f.session.read_bytes()
    interrupt(f)
    f.cmd("!s")
    t = f.wait(
        lambda t: all(t["muted_workers"][i]["pid"] for i in (0, 3, 4)), timeout=12
    )
    assert t["generation"] > s["generation"]
    assert [w["restart_required"] for w in t["muted_workers"]] == [
        False,
        True,
        True,
        False,
        False,
    ]
    assert [i for i, r in enumerate(t["routes"]) if r["state"] == "paused"] == [0]
    assert f.session.read_bytes() == paused
    print("Preserved intentional pause, stop and fault")
    interrupt(f)
    ticket = f.call("rack-preview", "--release")["expect"]
    f.edit("stop", "--release", expect=ticket)
    assert f.p.wait(3) == 0
    print("Stopped during outage")
