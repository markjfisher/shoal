"""Actual input, private Sway and independently audited private PipeWire."""

from contextlib import ExitStack
import signal
from pathlib import Path
import os, json, time, sys, subprocess as sp
from sessions import f, it, Panel, SOURCE

it.OUT = Path("target/m2-d")
it.OUT.mkdir(exist_ok=True)
it.CLI = Path(os.environ.get("SHOAL_GUI_CLI", it.CLI)).resolve()


def check(stack, mode):
    screen = f.display(stack)
    server, cmd, run, start, dump, root, env, _ = f.server(stack)
    socket = root / f.REMOTE
    env.update(XDG_DATA_HOME=str(root / "data"))
    rows = f.verify(run, dump, 0)
    external = [r for r in rows if r["type"] == "Link"]
    ids = {r["name"]: r["id"] for r in rows if r["type"] == "Node"}
    ports = {(r["node"], r["name"]): r["id"] for r in rows if r["type"] == "Port"}
    src, dst = ids["games_sink"], ids["recorder_sink"]
    pair = [
        (ports[src, "monitor_" + c], ports[dst, "playback_" + c]) for c in ("FL", "FR")
    ]
    source = json.loads(SOURCE.read_text())
    source["nodes"] = [
        dict(n, position=None) for n in source["nodes"] if n["key"] in ("games", "late")
    ]
    source["routes"] = source["routes"][-1:]
    file = root / "sample.json"
    file.write_text(json.dumps(source))
    run(it.CLI, "--import", file, "studio")

    def doc():
        return json.loads((root / "data/shoal/sessions/studio.json").read_text())

    def defaults():
        return [o for o in dump() if f.m0["kind"](o) == "Metadata"], {
            p.name: p.read_bytes() for p in root.glob("*.conf")
        }

    before = defaults()
    if mode == "late":
        env["SHOAL_TEST_LATE_CONFIRM"] = "1"
    if mode.startswith("failure"):
        env["SHOAL_TEST_REJECT_RIGHT"] = "1"
    base = [it.CLI, "--remote", socket, "--session", "studio"]

    def call(*args):
        r = sp.run([*base, *args, "--json"], env=env, capture_output=True, timeout=4)
        assert r.returncode in (0, 1), r.stdout[:300]
        return json.loads(r.stdout)

    manager = start(*base, "serve")
    time.sleep(0.2)

    def launch():
        def attach(*args):
            return start(*args, "--session", "studio", "--attach")

        d = Panel(
            attach, screen, env, socket, expected=[22, 87, len(call("status")["links"])]
        )
        assert not d.view["patching"]
        return d

    d = launch()

    def wait(pred):
        end = time.monotonic() + 3
        while time.monotonic() < end:
            d.send("frame")
            if pred():
                return
        raise AssertionError(
            [
                d.view[k]
                for k in ["buttons", "notice", "result", "phase", "owned", "session"]
            ]
        )

    def action(button):
        t = time.monotonic()
        d.button(button)
        d.finish(t)
        d.send("frame")

    def audit(*ops):
        events = [(op, k) for op, _, k in cmd("a") if k != "Client"]
        assert events == [(op, "Link") for op in ops], events

    def observed(expected):
        live = f.verify(run, dump, None)
        assert all(r in live for r in external)
        extras = [r for r in live if r["type"] == "Link" and r not in external]
        assert sorted((r["output_port"], r["input_port"]) for r in extras) == sorted(
            expected
        ), extras
        return {r["id"]: r["serial"] for r in extras}

    def coords(i=0, j=None):
        return d.point(src, 362, 62 + i * 24), d.point(
            dst, 0, 62 + (i if j is None else j) * 24
        )

    def inspect(i=0, j=None):
        d.click(tuple((a + b) / 2 for a, b in zip(*coords(i, j))))
        d.send("frame")
        assert d.view["wire"] is not None, d.view["buttons"]

    def reset():
        d.send("escape")
        d.send("frame")

    def create(i, j, expected, shot=None):
        t = d.finish(d.drag(*coords(i, j), shot, expected))
        d.send("frame")
        print("drag ms", t, d.view["result"])
        return t

    cmd("a")
    if mode == "workflow":
        d.capture("preview")
    action("activate")
    wait(lambda: "enable" in d.view["buttons"])
    d.button("enable")
    wait(lambda: d.view["patching"])
    audit()
    if mode.startswith("failure"):
        old = mode == "failure_existing"
        if old:
            run("pw-link", "-r", f.REMOTE, *map(str, pair[0]))
            original = observed(pair[:1])
            wait(lambda: d.view["links"] == 17)
            audit("+")
        d.pairing(True)
        create(int(old), int(old), pair)
        assert "unknown input port" in str(d.view["result"])
        assert all(r["paused"] for r in doc()["routes"][1:])
        if old:
            assert observed(pair[:1]) == original
            audit()
        else:
            assert "Rolled back" in str(d.view["result"])
            observed([])
            audit("+", "-")
            d.button("details")
            d.send("frame")
            d.capture("rollback")
    elif mode == "late":
        d.drag(*coords(), expected=pair[:1])
        time.sleep(5.25)
        wait(lambda: not d.view["patching"])
        assert d.view["links"] == 17 and not d.view["owned"]
        assert doc()["routes"][-1]["paused"]
        d.capture("late")
        wait(lambda: len(d.view["owned"]) == 1 and not d.view["pending"])
        assert not d.view["patching"]
        observed(pair[:1])
        audit("+")
        assert not doc()["routes"][-1]["paused"] and call("status")["submissions"] == 1
    elif mode == "silent":
        server.send_signal(signal.SIGSTOP)
        try:
            d.drag(*coords(), expected=pair[:1])
            time.sleep(5.3)
            wait(lambda: not d.view["patching"])
            d.capture("unknown")
            assert "Unknown" in str(d.view["result"]) or d.view["pending"]
        finally:
            server.send_signal(signal.SIGCONT)
        # A silent server crosses the observer's four-second deadline first.
        # Wait for resync, then verify uncertainty is persisted without replay.
        time.sleep(0.6)
        current = call("status")
        assert (
            current["service"] == "inactive"
            and current["routes"][-1]["desired"] == "paused"
        )
        assert "Disconnected" in d.view["phase"]
        d.send("retry")
        wait(lambda: "activate" in d.view["buttons"])
        assert not d.view["patching"] and not d.view["owned"]
        observed([])
        changes = [op for op, _, k in cmd("a") if k == "Link"]
        print("interrupted creation event audit", changes)
        assert changes in ([], ["+", "-"]) and current["submissions"] == 1
        assert doc()["routes"][-1]["paused"]
    elif mode == "cycles":
        for n in [1, 2]:
            d.pairing(n == 2)
            durations = []
            for _ in range(10):
                elapsed = create(0, 0, pair[:n])
                assert set(observed(pair[:n])) == set(d.view["owned"])
                audit(*("+" * n))
                inspect()
                if n == 2:
                    d.button("remove_pair")
                    assert d.view["modal"]
                    start_time = time.monotonic()
                    action("confirm")
                    removal = (time.monotonic() - start_time) * 1000
                else:
                    removal = d.remove()
                durations.append((elapsed, round(removal, 2)))
                reset()
                observed([])
                audit(*("-" * n))
                assert len(doc()["routes"]) == 1
            print(n, "leg create/remove ms", durations)
    elif mode == "recovery":
        create(0, 0, pair[:1])
        audit("+")
        run("pw-link", "-r", f.REMOTE, "-d", *map(str, pair[0]))
        wait(lambda: not d.view["owned"])
        audit("-")
        assert "Diverged" in doc()["routes"][1]["paused"]
        call("stop", "--expect", call("status")["expect"])
        manager.wait(2)
        wait(lambda: "Disconnected" in d.view["phase"])
        assert not d.view["patching"]
        d.capture("offline")
        manager = start(*base, "serve")
        time.sleep(0.25)
        d.send("retry")
        wait(lambda: "activate" in d.view["buttons"])
        action("activate")
        assert not d.view["patching"] and not d.view["owned"]
        audit()
        cmd("+")
        wait(lambda: len(d.view["owned"]) == 1)
        events = [k for op, _, k in cmd("a") if k != "Client"]
        assert events == ["Node"] + ["Port"] * 4 + ["Link"], events
        current = call("status")
        assert (
            current["routes"][0]["state"] == "satisfied"
            and current["routes"][1]["state"] == "paused"
        )
        d.button("enable")
        d.button("routes")
        wait(lambda: "resume1" in d.view["buttons"])
        d.capture("restart")
        action("resume1")
        wait(lambda: len(d.view["owned"]) == 2 and not d.view["pending"])
        audit("+")
        d.button("review1")
        action("forget1")
        wait(lambda: len(d.view["owned"]) == 1)
        audit("-")
        assert len(doc()["routes"]) == 1
    elif mode == "external":
        run("pw-link", "-r", f.REMOTE, *map(str, pair[0]))
        wait(lambda: d.view["links"] == 17)
        original = observed(pair[:1])
        audit("+")
        d.pairing(True)
        create(1, 1, pair)
        assert (
            len(doc()["routes"]) == 2 and doc()["routes"][1]["input"]["channel"] == "FR"
        )
        audit("+")
        inspect()
        assert "remove" not in d.view["buttons"]
        d.capture("external")
        action("manage")
        assert len(doc()["routes"]) == 3 and len(d.view["owned"]) == 1
        d.send("delete")
        d.button("routes")
        d.button("review2")
        action("forget2")
        assert len(doc()["routes"]) == 2
        assert original.items() <= observed(pair).items()
        audit()
    elif mode == "mix":
        app = ids["app0"]
        a = d.point(app, 362, 62)
        b = d.point(dst, 0, 62)
        out = ports[app, "monitor_FL"]
        app_pair = (out, pair[0][1])
        d.finish(d.drag(a, b, expected=[app_pair]))
        old = observed([app_pair])
        audit("+")
        create(0, 0, pair[:1])
        assert old.items() <= observed([app_pair, pair[0]]).items()
        audit("+")
        d.pairing(True)
        aux = ids["capture"]
        route = (ports[aux, "capture_AUX0"], pair[0][1])
        d.finish(d.drag(d.point(aux, 362, 62), b, expected=[route]))
        assert old.items() <= observed([app_pair, pair[0], route]).items()
        audit("+")
        assert len(doc()["routes"]) == 4 and not d.view["session"]["dirty"]
        d.capture("mix")
        d.pointer("down", (18, 95))
        d.pointer("move", (1890, 965))
        d.pointer("up", (1890, 965))
        d.pointer("right", (18, 95))
        d.pointer("release", (18, 95))
        d.button("removable")
        d.send("delete")
        d.button("cancel")
        audit()
        d.send("delete")
        action("confirm")
        observed([])
        audit("-", "-", "-")
        assert len(doc()["routes"]) == 1
    elif mode == "concurrent":

        def move():
            pt = d.point(ids["games_sink"])
            d.pointer("down", pt)
            end = pt[0] - 20, pt[1] + 10
            d.pointer("move", end)
            d.pointer("up", end)
            d.send("frame")
            assert d.view["session"]["dirty"]

        move()
        create(0, 0, pair[:1])
        audit("+")
        assert all(n["position"] is None for n in doc()["nodes"])
        d.send("save")
        d.send("frame")
        assert not d.view["session"]["dirty"] and len(doc()["routes"]) == 2
        assert any(n["position"] for n in doc()["nodes"])
        move()
        other = doc()
        other["bookmarks"][0]["name"] = "Other window"
        call("layout", json.dumps(other), "--expect", call("status")["expect"])
        wait(lambda: d.view["session"]["visible"])
        call("pause", "late-arrival", "--expect", call("status")["expect"])
        time.sleep(0.1)
        d.send("save")
        d.send("frame")
        assert (
            d.view["session"]["dirty"]
            and doc()["bookmarks"][0]["name"] == "Other window"
        )
        d.button("discard")
        d.send("frame")
        assert not d.view["session"]["dirty"] and doc()["routes"][0]["paused"]
        audit()
    elif mode == "workflow":
        d.pairing(True)
        a, b = coords()
        d.pointer("down", a)
        d.pointer("move", b)
        assert len(d.view["preview"]) == 2
        invalid = d.point(dst, 362, 62)
        d.pointer("move", invalid)
        assert d.view["invalid"] and not d.view["preview"]
        previous = d.view["submitted"]
        d.pointer("up", invalid)
        d.drag(a, (55, 700))
        audit()
        d.pointer("down", a)
        d.pointer("move", b)
        cmd("t")
        time.sleep(0.15)
        d.pointer("up", b)
        assert d.view["submitted"] == previous and "changed" in d.view["notice"]
        audit()
        for i in (0, 1):
            j = 1 - i
            cross = (pair[i][0], pair[j][1])
            create(i, j, [cross])
            observed([cross])
            audit("+")
            inspect(i, j)
            d.send("delete")
            d.finish(time.monotonic())
            reset()
            observed([])
            audit("-")
        create(0, 0, pair, "stereo")
        assert len(doc()["routes"]) == 3
        owned = observed(pair)
        audit("+", "+")
        inspect()
        d.capture("managed")
        d.remove()
        reset()
        observed(pair[1:])
        audit("-")
        assert len(doc()["routes"]) == 2
        seq = d.view["submitted"]
        d.drag(*coords(1))
        assert d.view["submitted"] == seq
        d.pairing(False)
        create(0, 0, pair[:1])
        observed(pair)
        audit("+")
        run("pw-link", "-r", f.REMOTE, "-d", *map(str, pair[0]))
        wait(lambda: len(d.view["owned"]) == 1)
        d.button("routes")
        wait(lambda: "resume2" in d.view["buttons"])
        d.capture("divergence")
        audit("-")
        action("resume2")
        wait(lambda: len(d.view["owned"]) == 2 and not d.view["pending"])
        audit("+")
        action("pause1")
        assert doc()["routes"][1]["paused"]
        d.button("routes")
        d.send("frame")
        d.resize(2560, 1440)
        d.send("fit")
        d.capture("medium")
        d.resize(3840, 2160)
        d.send("fit")
        d.capture("desktop")
        observed(pair)
        d.resize(1920, 1080)
        d.send("fit")
        d.close()
        d = launch()
        d.capture("reconnect")
        assert len(d.view["owned"]) == 2
        d.enable()
        d.send("fit")
        d.send("frame")
        d.pointer("down", (18, 95))
        d.pointer("move", (1890, 965))
        d.capture("marquee")
        d.pointer("up", (1890, 965))
        d.send("delete")
        assert not d.view["modal"]
        bg = (18, 95)

        def menu(key, shot=None):
            d.pointer("right", bg)
            d.pointer("release", bg)
            d.send("frame")
            if shot:
                d.capture(shot)
            d.button(key)
            d.send("frame")

        menu("Top", "menu")
        d.send("undo")
        d.capture("undo")
        menu("removable")
        assert len(d.view["selected_links"]) == 2
        d.send("delete")
        d.send("frame")
        d.capture("batch")
        action("confirm")
        assert len(doc()["routes"]) == 1
        observed([])
        audit("-", "-")
        reset()
        d.button("views")
        d.button("recall0")
        d.send("frame")
        d.capture("bookmark")
    d.close()
    call("stop", "--expect", call("status")["expect"])
    manager.wait(2)
    assert defaults() == before
    print("PASS", mode)


if __name__ == "__main__":
    for mode in sys.argv[1:] or [
        "workflow",
        "silent",
        "late",
        "cycles",
        "failure",
        "failure_existing",
        "mix",
        "external",
        "concurrent",
        "recovery",
    ]:
        with ExitStack() as stack:
            check(stack, mode)
