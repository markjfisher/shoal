"""Two view-only Wayland clients on the disposable, muted C4 fixture."""

from contextlib import ExitStack
from pathlib import Path
import sys, time, json, socket
from concurrent.futures import ThreadPoolExecutor
import subprocess as sp
from c4 import Fixture, worker, voice, stereo, matrix, studio, route, port, sink
from lab import by

sys.path.insert(0, str(Path("tests/m1").resolve()))
from patch import Panel, it, f as qa

it.OUT = Path("target/d1")
it.OUT.mkdir(exist_ok=True)


def check(stack):
    f = Fixture(stack)
    it.CLI = f.base[0]
    s = f.service()

    def attach(*args):
        return f.start(*args, "--session", "studio", "--attach")

    screens = [qa.display(stack) for _ in range(2)]

    def launch(i, counts=None):
        return Panel(attach, screens[i], f.env, f.socket, expected=counts)

    def unchanged():
        v = f.wait()
        return (
            f.session.read_bytes(),
            f.session.stat().st_mtime_ns,
            v["submissions"],
            f.links(),
            [(w["pid"], w["generation"], w["binding"]) for w in v["muted_workers"]],
        )

    f.cmd("a")
    first = unchanged()
    d, e = windows = [launch(i) for i in range(2)]

    def compare(label, s, nlinks):
        f.check(s)
        dump = f.dump()
        nodes, ports = by(dump, "Node"), by(dump, "Port")
        assert len(s["links"]) == nlinks
        expected = {}
        for w, r in zip(s["muted_workers"], studio["racks"], strict=True):
            plan = r["plan"]
            assert w["id"] == plan["id"]
            name = f'shoal-{s["uuid"]}-{w["id"]}'
            b = w["binding"]
            if not b:
                assert not any(n["props"]["node.name"] == name for n in nodes.values())
                continue
            node = b["node"]["id"]
            props = nodes[node]["props"]
            assert props["object.serial"] == b["serial"] and props["node.name"] == name
            expected[str(node)] = r["name"]
            declared = [
                (side, p["port"])
                for side in ("input", "output")
                for p in plan[side + "s"]
            ]
            for (key, t, serial), (side, p) in zip(b["ports"], declared, strict=True):
                info = ports[t["id"]]
                props = info["props"]
                assert (
                    key == p["id"]
                    and props["node.id"] == node
                    and props["object.serial"] == serial
                )
                assert (
                    info["direction"] == side
                    and props.get("audio.channel") == p["channel"]
                )
                assert props["port.name"] == "port-" + key.replace("-", "")
                expected[str(t["id"])] = p["label"]
        start = time.monotonic()
        for win in windows:
            while True:
                win.send("frame")
                v = win.view
                assert (
                    v["phase"] == "Live" and not v["patching"] and not v["submitted"]
                ), v["phase"]
                a = v["racks"]
                if (
                    a["instance"] == s["instance"]
                    and v["links"] == nlinks
                    and a["routes"] == s["routes"]
                    and a["labels"] == expected
                    and all(
                        row == {k: w[k] for k in row}
                        for row, w in zip(a["workers"], s["muted_workers"], strict=True)
                    )
                ):
                    break
                assert time.monotonic() - start < 5, (
                    label,
                    v["links"],
                    a["labels"],
                    a["routes"] == s["routes"],
                )
            assert {k for k in v["buttons"] if k.startswith("definition")} == {
                f"definition{i}" for i,w in enumerate(s["muted_workers"]) if not w["binding"]
            }
            assert len(v["positions"]) == len(nodes) and v["ports"] == len(ports)
            assert sorted(v["owned"]) == sorted(
                l["token"]["id"] for l in s["links"] if l["owned"]
            )
            assert not {"enable", "activate"} & v["buttons"].keys()
        w = worker(s)
        print(
            label,
            len(nodes),
            len(ports),
            nlinks,
            w["state"],
            w["generation"],
            (w["binding"] or {}).get("serial"),
            "owners",
            len(v["owned"]),
        )

    def shot(name, win=d):
        win.send("move 50 45")
        win.send("frame")
        win.capture(name)

    compare("inactive", s, 16)
    shot("inactive")
    assert first == unchanged() and not [a for a in f.cmd("a") if a[2] != "Client"]
    f.edit("activate")
    s = f.settled(3)
    compare("activated", s, 19)
    (endpoint,) = (f.root / "shoal").glob("*.sock")

    def snapshot():
        with socket.socket(socket.AF_UNIX) as client:
            client.settimeout(3)
            client.connect(str(endpoint))
            msg = dict(
                version=1,
                remote=str(f.socket),
                session="studio",
                op="canvas",
                release=False,
            )
            client.sendall(json.dumps(msg).encode() + b"\n")
            return json.loads(client.makefile("rb").readline())

    old = snapshot()
    original = unchanged()
    f.cmd("a")
    d.button("rack2")
    shot("normal")
    assert d.view["racks"]["detail"] == matrix
    b = worker(s)["binding"]
    for i in [0, 1]:
        d.button(f"rack_pin{i}")
        d.send("frame")
        assert d.view["port"] == b["ports"][i][1]["id"]
    d.button("rack_diagnostics")

    def resize(w, h):
        sp.run(
            ["swaymsg", f"output HEADLESS-1 mode {w}x{h}"],
            env=d.screen,
            check=True,
            stdout=sp.DEVNULL,
        )
        deadline = time.monotonic() + 3
        while True:
            d.send("frame")
            if d.view["size"][0] == w - 68 - 398:
                break
            assert time.monotonic() < deadline, d.view["size"]

    resize(3840, 2160)
    shot("identifiers")
    resize(1920, 1080)
    d.button("rack_diagnostics")
    d.button("rack_back")
    d.button("rack2")
    e.button("routes")
    shot("missing", e)
    e.button("routes")
    link = f.route(s, "feed")["links"][0]["token"]["id"]
    d.button(f"rack_link{link}")
    d.send("frame")
    assert d.view["wire"] == link
    d.send("save")
    d.send("delete")
    d.send("find")
    d.send("frame")
    d.send("text Aux B")
    d.send("enter")
    d.send("frame")
    assert d.view["port"] == b["ports"][1][1]["id"]
    compare("read only", s, 19)
    assert unchanged() == original and not [a for a in f.cmd("a") if a[2] != "Client"]
    f.edit("pause", "mix")
    f.edit("rack-stop", matrix, "--release")
    v = f.gone()
    compare("stop", v, 17)
    shot("stopped")
    assert d.view["racks"]["detail"] == matrix
    assert all(f"rack_pin{i}" in d.view["disabled"] for i in range(5))

    def restart(prev, count):
        f.edit("rack-restart", matrix)
        s = f.settled(count)
        a, b = worker(prev), worker(s)
        assert (
            a["generation"] < b["generation"]
            and a["binding"]["serial"] != b["binding"]["serial"]
        )
        for key in (voice, stereo):
            for field in ("binding", "generation", "pid"):
                assert worker(prev, key)[field] == worker(s, key)[field]
        compare("restart", s, 16 + count)
        return s

    s = restart(s, 2)
    assert f.route(s, "mix")["state"] == "paused"
    d.button("rack_pin3")
    shot("paused")
    f.edit("resume", "mix")
    s = f.settled(3)
    compare("resume", s, 19)
    f.cmd("+")
    compare("arrival", f.settled(4), 20)
    f.cmd("-")
    s = f.settled(3)
    compare("missing again", s, 19)
    v = f.break_link(s, "feed")
    compare("diverged", v, 18)
    shot("diverged")
    v = f.crash(v)
    compare("crash", v, 17)
    shot("failed")
    assert d.view["racks"]["detail"] == matrix
    s = restart(s, 2)
    assert f.route(s, "feed")["state"] == "paused"
    f.edit("resume", "feed")
    s = f.settled(3)
    compare("restored", s, 19)
    d.button("rack_back")
    d.button("rack2")
    shot("restored")
    f.stop()
    for win in windows:
        win.send("frame")
        assert "Disconnected" in win.view["phase"] and "racks" not in win.view
    v = f.service()
    assert v["instance"] != s["instance"]
    start = time.monotonic()
    for win in windows:
        win.send("retry")
    compare("replaced", v, 16)
    ms = (time.monotonic() - start) * 1000
    print("reattach ms", round(ms, 2))
    assert ms < 5000
    f.edit("activate")
    s = f.settled(3)
    compare("reactivated", s, 19)
    original = unchanged()
    f.cmd("a")
    d.proc.kill()
    d.proc.wait(3)
    windows.pop(0)
    compare("kill", s, 19)
    sp.run(["swaymsg", "kill"], env=e.screen, check=True, stdout=sp.DEVNULL)
    assert e.proc.wait(4) == 0
    assert original == unchanged() and not [a for a in f.cmd("a") if a[2] != "Client"]
    current = snapshot()
    f.stop()
    replay(endpoint, current, old, launch)

    # The standard document's late endpoint is a sink. Reverse the role
    # on another disposable copy to exercise a source arriving and leaving.
    f.configure([route("late-source", sink("late", out=True), port(matrix, "inputs"))])
    f.service()
    f.edit("activate")
    s = f.wait(lambda s: all(w["binding"] for w in s["muted_workers"]))
    d = launch(0, [25, 98, 16])
    windows[:] = [d]
    compare("source missing", s, 16)
    d.button("rack2")
    shot("source-missing", d)
    f.cmd("+")
    compare("source arrived", f.settled(1), 17)
    f.cmd("-")
    s = f.wait(lambda s: f.route(s, "late-source")["state"] == "waiting")
    compare("source gone", s, 16)
    a = worker(s, voice)["binding"]["ports"][-1][1]["id"]
    b = worker(s)["binding"]["ports"][1][1]["id"]
    f.link(a, b)
    s = f.wait(lambda s: len(s["links"]) == 17)
    compare("external incident", s, 17)
    link = next(l for l in s["links"] if l["from"][1]["id"] == a)
    assert not link["owned"]
    shot("external", d)
    d.button(f"rack_link{link['token']['id']}")
    d.send("frame")
    assert d.view["wire"] == link["token"]["id"]
    d.send("delete")
    d.close()
    f.check(s)
    f.link("-d", link["token"]["id"])
    f.wait(lambda s: len(s["links"]) == 16)
    f.stop()
    print("PASS D1")


def replay(endpoint, current, old, launch):
    # Only after the private manager has exited. Serve a real canvas snapshot
    # followed by controlled ordering and identity errors to the actual GUI.
    with socket.socket(socket.AF_UNIX) as server:
        server.bind(str(endpoint))
        server.listen()
        server.settimeout(4)
        for case, refusal in [
            ("binding", "Stale rack port"),
            ("instance", "Manager identity changed"),
            ("mute", "Unexpected worker identity or safety state"),
        ]:

            def send(value):
                peer.sendall(json.dumps(value).encode() + b"\n")

            def progress():
                connection, _ = server.accept()
                connection.settimeout(3)
                assert (
                    json.loads(connection.makefile("rb").readline())["op"] == "canvas"
                )
                connection.sendall(json.dumps(current).encode() + b"\n")

                return connection

            with ThreadPoolExecutor(max_workers=1) as executor:
                greeting = executor.submit(progress)
                d = launch(0, [25, 98, 19])
                peer = greeting.result()
            seq = current["sequence"]

            def wait(phase):
                start = time.monotonic()
                while True:
                    d.send("frame")
                    if phase in d.view["phase"]:
                        return
                    assert time.monotonic() - start < 3, d.view["phase"]

            send(
                dict(
                    current,
                    sequence=seq + 1,
                    code=4,
                    phase={"Incomplete": "registering"},
                )
            )
            wait("Incomplete")
            send(dict(current, sequence=seq + 2))
            wait("Live")
            bad = dict(current, sequence=seq + 3)
            if case == "binding":
                bad = json.loads(json.dumps(bad))
                worker(bad)["binding"]["ports"][0] = worker(old)["binding"]["ports"][0]
            elif case == "mute":
                bad = json.loads(json.dumps(bad))
                worker(bad)["render_permitted"] = True
            else:
                bad = dict(old, sequence=seq + 3)
            send(bad)
            wait("Disconnected")
            reason = d.view["phase"]["Disconnected"]
            assert refusal in reason, reason
            assert "racks" not in d.view and not d.view["patching"]
            d.close()
            peer.close()
            print("PASS provisional recovery and refusal", case)
    endpoint.unlink()


with ExitStack() as stack:
    check(stack)
