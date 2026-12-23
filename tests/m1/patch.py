"""Exercise actual GUI controls against the private M0 server only."""

import time, sys, signal
from contextlib import ExitStack
from pathlib import Path
import interactions as it
import check as f

it.OUT = Path("target/m1-refinement")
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

    def pairing(self, enabled):
        if self.view["stereo"] != enabled:
            self.button("stereo")
        assert self.view["stereo"] == enabled

    def drag(self, out, inn, shot=None, expected=None):
        self.pointer("down", out)
        self.pointer("move", inn)
        if expected is not None:
            assert self.view["preview"] == [list(pair) for pair in expected], self.view
            assert not self.view["invalid"]
            assert {k for pair in expected for k in pair} <= set(
                self.view["highlighted"]
            )
        if shot:
            self.capture(shot)
        start = time.monotonic()
        self.pointer("up", inn)
        assert not self.view["modal"]
        return start

    def finish(self, start):
        operation = self.view["submitted"]
        assert operation > 0 and not self.view["modal"]
        while time.monotonic() - start < 2:
            self.send("frame")
            assert not self.view["modal"]
            if self.view["completed"] == operation:
                assert not self.view["pending"] and not self.view["cables"]
                return round((time.monotonic() - start) * 1000, 2)
        raise AssertionError(self.view)

    def remove(self, paired=False):
        start = time.monotonic()
        self.button("remove_pair" if paired else "remove")
        return self.finish(start)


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
        assert not d.view["stereo"]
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
        d.pairing(n == 2)
        seq = d.view["submitted"]
        start = d.drag(*coords(), "preview" if shot else None, pair[:n])
        assert d.view["submitted"] == seq + 1
        ms = d.finish(start)
        assert len(d.view["owned"]) == n and all(
            "Temporary" in l for l in d.view["result"]
        ), d.view["result"]
        assert set(check(pair[:n])) == set(d.view["owned"])
        audit(*("+" * n))
        if shot:
            d.capture("created")
        return ms

    if mode in ("pause", "pause-loss"):
        from concurrent.futures import ThreadPoolExecutor

        server.send_signal(signal.SIGSTOP)
        d.drag(*coords(), expected=pair[:1])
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
            and len(d.view["result"]) == 1
        )
        assert "Temporary" in d.view["result"][0] and d.view["links"] == 17
        assert (mode == "pause-loss") == ("Disconnected" in d.view["phase"])
        print(
            mode,
            "ms",
            elapsed,
            "revision delta",
            d.view["revision"] - rev,
            d.view["phase"],
            d.view["result"],
        )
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
        server.send_signal(signal.SIGSTOP)
        d.drag(*coords(), expected=pair[:1])
        time.sleep(0.1)
        d.send("frame")
        assert d.view["pending"] and d.view["links"] == 16 and not d.view["owned"]
        assert d.view["cables"] == 1
        d.capture("pending")
        d.drag(d.point(src, 362, 86), d.point(dst, 0, 86))
        assert d.view["submitted"] == 1 and "pending" in d.view["notice"]

        server.kill()
        server.wait(2)
        time.sleep(0.15)
        d.send("frame")
        assert (
            "Disconnected" in d.view["phase"]
            and not d.view["patching"]
            and not d.view["owned"]
        )
        assert not d.view["pending"] and "unknown" in d.view["result"][0]
        assert not d.view["notice"] and "details" in d.view["buttons"]
        d.capture("unknown")
        d.close()
        print("PASS loss", d.view["phase"])
        return
    if mode == "reverse":
        a, b = coords()
        d.pointer("down", b)
        d.pointer("move", d.point(src, 0, 62))
        assert "direction" in d.view["invalid"] and not d.view["preview"]
        d.pointer("move", d.point(dst, 362, 62))
        assert "feedback" in d.view["invalid"] and not d.view["preview"]
        d.pointer("move", a)
        assert d.view["preview"] == [list(pair[0])]
        d.pointer("up", a)
        d.finish(time.monotonic())
        assert set(check(pair[:1])) == set(d.view["owned"])
        audit("+")
        seq = d.view["submitted"]
        d.drag(b, a)
        assert d.view["submitted"] == seq
        audit()
        d.close()
        time.sleep(0.15)
        check()
        audit("-")
        d = launch()
        d.pairing(True)
        a, b = coords()
        d.finish(d.drag(b, a, expected=pair))
        assert set(check(pair)) == set(d.view["owned"])
        audit("+", "+")
        d.close()
        print("PASS input-first single and stereo patching, duplicate and invalid targets")
        return
    if mode == "cross":
        d.pairing(True)
        a, b = coords()
        d.pointer("down", a)
        d.pointer("move", b)
        assert len(d.view["preview"]) == 2
        invalid = d.point(dst, 362, 62)
        d.pointer("move", invalid)
        assert d.view["invalid"] and not d.view["preview"]
        d.pointer("up", invalid)
        assert not d.view["submitted"]
        audit()
        extra = []
        for i in (0, 1):
            j = 1 - i
            cross = (pair[i][0], pair[j][1])
            a, b = d.point(src, 362, 62 + i * 24), d.point(dst, 0, 62 + j * 24)
            d.finish(d.drag(a, b, expected=[cross]))
            extra.append(cross)
            assert set(check(extra)) == set(d.view["owned"])
            audit("+")
        d.close()
        time.sleep(0.15)
        check()
        audit("-", "-")
        print("PASS temporary cross-channel and invalid hover")
        return
    if mode == "guards":
        a, b = coords()
        d.button("mode")
        d.drag(a, b)
        assert not d.view["patching"] and not d.view["submitted"]
        d.enable()
        for end, reason, name in [
            (d.point(dst, 362, 62), "direction", "direction"),
            (d.point(src, 0, 62), "feedback", "feedback"),
        ]:
            d.pointer("down", a)
            d.pointer("move", end)
            assert reason in d.view["invalid"] and not d.view["preview"], d.view
            d.capture(name)
            d.pointer("up", end)
            assert reason in d.view["notice"] and not d.view["modal"]
        d.drag(a, (60, 700))
        assert not d.view["notice"] and not d.view["submitted"]
        d.pointer("down", a)
        d.pointer("move", b)
        d.send("escape")
        d.pointer("up", b)
        assert not d.view["submitted"]
        d.pointer("down", a)
        cmd("t")
        time.sleep(0.1)
        d.pointer("up", b)
        d.send("frame")
        assert not d.view["submitted"] and "changed" in d.view["notice"]
        d.capture("stale")
        audit()
        check()
        d.resize(2560, 1440)
        d.send("fit")
        d.pairing(True)
        a, b = coords()
        d.pointer("down", a)
        d.pointer("move", b)
        d.capture("desktop")
        d.send("escape")
        d.pointer("up", b)
        assert not d.view["submitted"]
        d.resize(3840, 2160)
        d.send("fit")
        create(2)
        inspect()
        assert d.view["wire"] in d.view["owned"]
        d.capture("large")
        d.remove()
        assert len(d.view["owned"]) == 1
        d.capture("individual")
        check(pair[1:])
        audit("-")
        d.send("escape")
        d.send("frame")
        a, b = d.point(src, 362, 86), d.point(dst, 0, 86)
        d.click(tuple((x + y) / 2 for x, y in zip(a, b)))
        d.send("frame")
        d.remove()
        audit("-")
        d.send("escape")
        d.send("frame")
        # AUX output must remain single even when Stereo is on.
        aux = ids["capture"]
        route = (ports[aux, "capture_AUX0"], pair[0][1])
        d.finish(d.drag(d.point(aux, 362, 62), coords()[1], "aux", [route]))
        assert set(check([route])) == set(d.view["owned"])
        run("pw-link", "-r", f.REMOTE, "-d", *map(str, route))
        audit("+", "-")
    elif mode == "fanout":
        # Existing app0 FL already feeds Games. Add an unused input separately.
        app = ids["app0"]
        route = (ports[app, "monitor_FL"], ports[dst, "playback_FL"])
        d.finish(d.drag(d.point(app, 362, 62), d.point(dst, 0, 62), expected=[route]))
        assert set(check([route])) == set(d.view["owned"])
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
                times.append((t, d.remove(n == 2)))
                assert not d.view["owned"] and all(
                    "Removed" in l for l in d.view["result"]
                )
                d.send("escape")
                d.send("frame")
                check()
                audit(*("-" * n))
            print(n, "leg create/remove ms", times)
        # Fan-out from an already connected app to an occupied input.
        target = ids["music_sink"]
        a, b = d.point(ids["app0"], 362, 62), d.point(target, 0, 62)
        extra = (ports[ids["app0"], "monitor_FL"], ports[target, "playback_FL"])
        d.pairing(False)
        d.finish(d.drag(a, b, "contributors", [extra]))
        old = check([extra])
        assert set(old) == set(d.view["owned"])
        seq = d.view["submitted"]
        d.drag(a, b)
        assert d.view["submitted"] == seq and not d.view["notice"]
        audit("+")
        # A third source on this same input must leave both earlier links intact.
        app = ids["app2"]
        third = (ports[app, "monitor_FL"], extra[1])
        d.finish(d.drag(d.point(app, 362, 62), b, expected=[third]))
        group = check([extra, third])
        assert old.items() <= group.items() and set(group) == set(d.view["owned"])
        d.capture("mix")
        run("pw-link", "-r", f.REMOTE, "-d", *map(str, third))
        audit("+", "-")
        assert check([extra]) == old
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
            d.pairing(True)
            a, b = (
                (d.point(src, 362, 86), d.point(dst, 0, 86)) if existing else coords()
            )
            d.finish(d.drag(a, b, expected=pair))
            d.capture("failure-notice")
            d.button("details")
            d.send("frame")
            print("server rejection", d.view["result"])
            assert "unknown input port" in d.view["result"][1] and not d.view["owned"]
            if existing:
                assert check(pair[:1]) == original
                audit()
                run("pw-link", "-r", f.REMOTE, "-d", *map(str, pair[0]))
                audit("-")
            else:
                assert "Rolled back" in d.view["result"][0]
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
        "reverse",
        "cross",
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
