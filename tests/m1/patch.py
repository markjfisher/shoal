"""Exercise actual GUI controls against the private M0 server only."""

import time, sys, signal
from contextlib import ExitStack
from pathlib import Path
import interactions as it
import check as f

it.OUT = Path("target/m1-slice3")
it.OUT.mkdir(exist_ok=True)
it.CLI = f.m0["CLI"]


class Panel(it.Driver):
    def click(self, pt):
        for action in ("move", "down", "up"):
            self.pointer(action, pt)

    def button(self, name):
        self.send("frame")
        self.send("frame")
        assert name in self.view["buttons"], (
            name,
            self.view["buttons"],
            self.view["lines"],
        )
        self.click(self.view["buttons"][name])

    def enable(self):
        assert not self.view["patching"]
        self.button("mode")
        self.button("enable")
        self.send("frame")
        assert self.view["patching"]

    def drag(self, out, inn, shot=False):
        self.pointer("down", out)
        self.pointer("move", inn)
        if shot:
            self.capture("drag")
        self.pointer("up", inn)
        self.send("frame")
        self.send("frame")

    def apply(self):
        start = time.monotonic()
        self.button("apply")
        while time.monotonic() - start < 2:
            self.send("frame")
            if "done" in self.view["buttons"]:
                return round((time.monotonic() - start) * 1000, 2)
        raise AssertionError(self.view)


def run_test(stack, mode):
    screen = f.display(stack)
    server, cmd, run, start, dump, root, env, diag = f.server(stack)
    rows = f.verify(run, dump, 0)
    monitor = f.m0["Monitor"](start, stack, root, rows)

    def defaults():
        return [o for o in dump() if f.m0["kind"](o) == "Metadata"], {
            p.name: p.read_bytes() for p in root.glob("*.conf")
        }

    before = defaults()
    ids = {r["name"]: r["id"] for r in rows if r["type"] == "Node"}
    ports = {(r["node"], r["name"]): r["id"] for r in rows if r["type"] == "Port"}
    src, dst = ids["games_sink"], ids["recorder_sink"]
    pair = [
        (ports[src, "monitor_" + ch], ports[dst, "playback_" + ch])
        for ch in ("FL", "FR")
    ]
    baseline = [r for r in rows if r["type"] == "Link"]
    cmd("a")

    def audit(*ops):
        changes = [(op, kind) for op, _, kind in cmd("a") if kind != "Client"]
        assert changes == [(op, "Link") for op in ops], changes

    def check(expected=()):
        data = f.verify(run, dump, None)
        assert all(r in data for r in baseline)
        extra = [r for r in data if r["type"] == "Link" and r not in baseline]
        assert sorted((r["output_port"], r["input_port"]) for r in extra) == sorted(
            expected
        ), extra
        assert all(r["state"] in ("active", "paused") for r in extra)
        return {r["id"]: r["serial"] for r in extra}

    def launch():
        d = Panel(start, screen, env, root / f.REMOTE)
        assert not d.view["owned"] and not d.view["patching"]
        d.enable()
        return d

    if mode == "failure":
        env["SHOAL_TEST_REJECT_RIGHT"] = "1"
    d = launch()

    def coords():
        return d.point(src, 362, 62), d.point(dst, 0, 62)

    def inspect():
        d.click(tuple((x + y) / 2 for x, y in zip(*coords())))
        d.send("frame")
        assert d.view["wire"] is not None, d.view["buttons"]

    def create(n, shot=False):
        d.drag(*coords(), shot)
        if n == 2:
            d.button("stereo")
        if shot:
            d.send("frame")
            d.capture("preview")
        ms = d.apply()
        assert len(d.view["owned"]) == n and all(
            "Temporary" in l for l in d.view["lines"]
        ), d.view["lines"]
        assert set(check(pair[:n])) == set(d.view["owned"])
        audit(*("+" * n))
        if shot:
            d.capture("created")
        d.button("done")
        return ms

    if mode in ("pause", "pause-loss"):
        from concurrent.futures import ThreadPoolExecutor

        d.drag(*coords())
        server.send_signal(signal.SIGSTOP)
        d.button("apply")
        time.sleep(0.1)
        d.send("frame")
        assert d.view["pending"] and d.view["operation"] == 1
        rev = d.view["revision"]

        def updates():
            time.sleep(0.15)
            server.send_signal(signal.SIGCONT)
            for _ in range(105):
                cmd("t")
                time.sleep(0.009)
            check(pair[:1])
            audit("+")
            if mode == "pause-loss":
                server.kill()
                server.wait(2)

        with ThreadPoolExecutor(1) as executor:
            changes = executor.submit(updates)
            elapsed = d.send("pause")
            assert changes.done()
            changes.result()
        assert 2000 <= elapsed < 4000 and d.view["revision"] > rev + 2
        assert (
            not d.view["pending"]
            and d.view["operation"] == 1
            and len(d.view["lines"]) == 1
        )
        assert "Temporary" in d.view["lines"][0] and d.view["links"] == 17
        assert (mode == "pause-loss") == ("Disconnected" in d.view["phase"])
        print(
            mode,
            "ms",
            elapsed,
            "revision delta",
            d.view["revision"] - rev,
            d.view["phase"],
            d.view["lines"],
        )
        d.button("done")
        for _ in range(3):
            d.send("frame")
            assert d.view["operation"] == 0
        d.close()
        if mode == "pause":
            check()
            audit("-")
            assert defaults() == before
        print("PASS", mode)
        return
    if mode == "loss":
        d.drag(*coords())
        server.send_signal(signal.SIGSTOP)
        d.button("apply")
        time.sleep(0.1)
        d.send("frame")
        assert d.view["pending"] and d.view["links"] == 16 and not d.view["owned"]
        d.capture("pending")
        server.kill()
        server.wait(2)
        time.sleep(0.15)
        d.send("frame")
        assert (
            "Disconnected" in d.view["phase"]
            and not d.view["patching"]
            and not d.view["owned"]
        )
        assert not d.view["pending"] and "unknown" in d.view["lines"][0]
        d.capture("unknown")
        d.button("done")
        d.close()
        print("PASS loss", d.view["phase"])
        return
    if mode == "guards":
        a, b = coords()
        d.button("mode")
        d.drag(a, b)
        assert not d.view["patching"] and "apply" not in d.view["buttons"]
        d.enable()
        d.drag(a, d.point(ids["recorder_sink"], 362, 62))
        assert "apply" not in d.view["buttons"]
        d.button("cancel")
        d.drag(a, d.point(src, 0, 62))
        assert "apply" not in d.view["buttons"]
        d.capture("feedback")
        d.button("cancel")
        d.pointer("down", a)
        cmd("t")
        time.sleep(0.1)
        d.pointer("up", b)
        d.send("frame")
        assert "apply" not in d.view["buttons"]
        d.capture("stale")
        d.button("cancel")
        audit()
        check()
        d.resize(2560, 1440)
        d.send("fit")
        d.drag(*coords())
        d.button("stereo")
        d.send("frame")
        d.capture("desktop")
        d.button("cancel")
        d.resize(3840, 2160)
        d.send("fit")
        create(2)
        inspect()
        assert d.view["wire"] in d.view["owned"]
        d.capture("large")
        d.button("remove")
        d.button("stereo")
        d.apply()
        audit("-", "-")
    elif mode == "fanout":
        # Existing app0 FL already feeds Games. Add an unused input separately.
        app = ids["app0"]
        route = (ports[app, "monitor_FL"], ports[dst, "playback_FL"])
        d.drag(d.point(app, 362, 62), d.point(dst, 0, 62))
        assert "fanin" not in d.view["buttons"]
        d.apply()
        assert set(check([route])) == set(d.view["owned"])
        d.button("done")
        run("pw-link", "-r", f.REMOTE, "-d", *map(str, route))
        check()
        audit("+", "-")
        # Near-coincident curves give a choice, never an arbitrary disconnect.
        null = ids["null_sink"]
        routes = [
            (ports[src, "monitor_" + ch], ports[null, "playback_" + ch])
            for ch in ("FL", "FR")
        ]
        for route in routes:
            run("pw-link", "-r", f.REMOTE, *map(str, route))
        check(routes)
        time.sleep(0.12)
        d.send("frame")
        a, b = d.point(src, 362, 62), d.point(null, 0, 62)
        d.click(tuple((x + y) / 2 for x, y in zip(a, b)))
        d.send("frame")
        assert (
            d.view["wire"] is None
            and "cancel" in d.view["buttons"]
            and "remove" not in d.view["buttons"]
        )
        d.capture("choice")
        d.button("cancel")
        for route in routes:
            run("pw-link", "-r", f.REMOTE, "-d", *map(str, route))
        audit("+", "+", "-", "-")
    elif mode == "cycles":
        for n in (1, 2):
            times = []
            for i in range(10):
                shot = n == 2 and not i
                t = create(n, shot)
                inspect()
                assert d.view["wire"] in d.view["owned"]
                if shot:
                    d.capture("inspect")
                d.button("remove")
                if n == 2:
                    d.button("stereo")
                times.append((t, d.apply()))
                assert not d.view["owned"] and all(
                    "Removed" in l for l in d.view["lines"]
                )
                d.button("done")
                d.send("escape")
                d.send("frame")
                check()
                audit(*("-" * n))
            print(n, "leg create/remove ms", times)
        # Fan-out from an already connected app to an occupied input.
        target = ids["music_sink"]
        a, b = d.point(ids["app0"], 362, 62), d.point(target, 0, 62)
        d.drag(a, b)
        d.button("apply")  # disabled
        check()
        audit()
        d.button("fanin")
        d.capture("contributors")
        d.apply()
        extra = (ports[ids["app0"], "monitor_FL"], ports[target, "playback_FL"])
        old = check([extra])
        assert set(old) == set(d.view["owned"])
        d.button("done")
        d.drag(a, b)
        d.button("apply")  # duplicate
        d.button("cancel")
        audit("+")
        run("pw-link", "-r", f.REMOTE, "-d", *map(str, extra))
        run("pw-link", "-r", f.REMOTE, *map(str, extra))
        new = check([extra])
        assert new != old
        time.sleep(0.12)
        d.send("frame")
        assert not d.view["owned"]
        run("pw-link", "-r", f.REMOTE, "-d", *map(str, extra))
        audit("-", "+", "-")
        print("confirmed fan-in and fan-out, duplicate, external replacement", old, new)
    elif mode == "failure":
        for existing in (False, True):
            if existing:
                run("pw-link", "-r", f.REMOTE, *map(str, pair[0]))
                original = check(pair[:1])
                time.sleep(0.1)
                audit("+")
            d.drag(*coords())
            d.button("stereo")
            d.apply()
            print("server rejection", d.view["lines"])
            assert "unknown input port" in d.view["lines"][1] and not d.view["owned"]
            if existing:
                assert check(pair[:1]) == original
                audit()
                run("pw-link", "-r", f.REMOTE, "-d", *map(str, pair[0]))
                audit("-")
            else:
                assert "Rolled back" in d.view["lines"][0]
                audit("+", "-")
                check()
                d.capture("failed")
            d.button("done")
    elif mode == "lifetime":
        for action in ("normal", "kill", "sever"):
            create(2)
            started = time.monotonic()
            if action == "normal":
                it.sp.run(["swaymsg", "kill"], env=screen, check=True)
                time.sleep(0.15)
                d.send("frame")
                d.capture("close")
                started = time.monotonic()
                d.button("close")
                assert d.proc.wait(3) == 0
            elif action == "kill":
                d.proc.kill()
                d.proc.wait(3)
            else:
                (client,) = [
                    obj["id"]
                    for obj in dump()
                    if f.m0["kind"](obj) == "Client"
                    and str(obj["info"]["props"].get("application.process.id"))
                    == str(d.proc.pid)
                ]
                run("pw-cli", "-r", f.REMOTE, "destroy", str(client))
                assert d.proc.poll() is None
            while len([r for r in f.NORMAL(dump()) if r["type"] == "Link"]) != 16:
                assert time.monotonic() - started < 5
            check()
            audit("-", "-")
            elapsed = time.monotonic() - started
            print(action, "release ms", round(elapsed * 1000, 3))
            assert elapsed < 5
            if action == "sever":
                d.close()
            d = launch()
            check()
            audit()
    d.close()
    check()
    assert defaults() == before
    # Independent event stream must contain no policy or unrelated object edits.
    monitor.process.terminate()
    monitor.thread.join(2)
    monitor.errors.seek(0)
    diag("pw-dump", monitor.errors.read())
    counts = it.Counter()
    while not monitor.batches.empty():
        for obj in monitor.batches.get():
            if "type" not in obj:
                continue
            kind = f.m0["kind"](obj)
            assert kind in ("Client", "Link", "Node", "Port"), kind
            counts[kind] += 1
    assert counts["Link"] > 0
    print("PASS", mode, counts)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions required")
    for mode in sys.argv[1:] or [
        "cycles",
        "fanout",
        "failure",
        "lifetime",
        "guards",
        "loss",
        "pause",
        "pause-loss",
    ]:
        with ExitStack() as stack:
            run_test(stack, mode)
