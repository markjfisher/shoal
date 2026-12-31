"""Release interaction checks against a private server and headless Wayland."""

import argparse
import json
import math
import queue
import statistics
import subprocess as sp
import threading
import time
from contextlib import ExitStack
from pathlib import Path
from collections import Counter
from itertools import combinations

import check as fixture

OUT = Path("target/m1-slice2")
OUT.mkdir(exist_ok=True)
CLI = fixture.m0["CLI"].parent.parent / "release" / "shoal"


class Driver:
    def __init__(self, start, screen, env, path, dense=False, expected=None):
        self.screen = screen
        env.update(
            WAYLAND_DISPLAY=screen["WAYLAND_DISPLAY"],
            LIBGL_ALWAYS_SOFTWARE="1",
            SHOAL_INTERACTION_TEST="dense" if dense else "baseline",
        )
        self.proc = start(CLI, "--remote", path, "--gui")
        self.frames = queue.Queue()

        def read():
            for line in self.proc.stdout:
                self.frames.put((time.monotonic(), json.loads(line)))

        threading.Thread(target=read, daemon=True).start()
        self.epoch = time.monotonic()
        self.seq = 0
        _, self.view = self.frames.get(timeout=5)
        time.sleep(0.25)
        self.send("frame")
        v = self.view
        assert [len(v["positions"]), v["ports"], v["links"]] == (
            expected or ([110, 435, 80] if dense else [22, 87, 16])
        )
        print(
            "scene", len(v["positions"]), v["ports"], v["links"], v["camera"], v["size"]
        )

    def send(self, event):
        self.seq += 1
        start = time.monotonic()
        self.proc.stdin.write((event + "\n").encode())
        self.proc.stdin.flush()
        while True:
            t, self.view = self.frames.get(timeout=3)
            if self.view["seq"] == self.seq:
                return (t - start) * 1000
            assert self.view["seq"] < self.seq and t - start < 3

    def point(self, node, dx=90, dy=18):
        s, x, y = self.view["camera"]
        a, b = self.view["positions"][str(node)]
        return x + (a + dx) * s, y + (b + dy) * s

    def pointer(self, action, point):
        return self.send(f"{action} {point[0]} {point[1]}")

    def capture(self, name):
        time.sleep(0.2)
        sp.run(["grim", OUT / (name + ".png")], env=self.screen, check=True)
        print(
            name,
            round(time.monotonic() - self.epoch, 3),
            self.view["revision"],
            self.view["selected"],
            self.view["port"],
            self.view["hover"],
            self.view["camera"],
        )

    def resize(self, w, h):
        sp.run(
            ["swaymsg", f"output HEADLESS-1 mode {w}x{h}"],
            env=self.screen,
            check=True,
            stdout=sp.DEVNULL,
        )
        time.sleep(0.35)
        self.send("frame")
        assert self.view["size"][0] == w - 68, self.view

    def close(self):
        self.proc.terminate()
        self.proc.wait(3)


def benchmark(driver, dense):
    d = driver
    ids = list(d.view["positions"])
    node = next(
        n for n in ids if 180 < d.point(n)[0] < 3200 and 140 < d.point(n)[1] < 1900
    )

    def script():
        yield "move 1630 1000"
        yield "wheel 1"
        yield "pan 1600 1100"
        yield "move 1640 1120"
        yield "end 1640 1120"
        yield "pan 1640 1120"
        yield "move 1600 1100"
        yield "end 1600 1100"
        yield "move 1630 1000"
        yield "wheel -1"
        x, y = d.point(node)
        before = node in map(str, d.view["selected"])
        yield f"add {x} {y}"
        yield f"unadd {x} {y}"
        assert before != (node in map(str, d.view["selected"]))
        # M2 A. Include a live marquee preview and undo a full group drag.
        yield "down 8 80"
        yield "move 1440 940"
        yield "move 3820 2040"
        yield "up 3820 2040"
        assert len(d.view["selected"]) >= 3 and int(node) in d.view["selected"]
        initial = d.view["positions"]
        yield f"down {x} {y}"
        yield f"move {x+24} {y+14}"
        yield f"up {x+24} {y+14}"
        assert d.view["positions"] != initial
        yield "undo"
        assert d.view["positions"] == initial

    for _ in range(2):
        for event in script():
            d.send(event)
    d.capture("dense" if dense else "benchmark")
    start = time.monotonic()
    samples = []
    while time.monotonic() - start < 30:
        for event in script():
            samples.append(d.send(event))
    duration = time.monotonic() - start
    time.sleep(1)
    while not d.frames.empty():
        d.frames.get()
    time.sleep(5)
    idle = d.frames.qsize()
    p95 = sorted(samples)[math.ceil(0.95 * len(samples)) - 1]
    print(
        "duration, samples, p50/p95/max ms, idle frames in 5 s",
        duration,
        len(samples),
        statistics.median(samples),
        p95,
        max(samples),
        idle,
    )
    (OUT / ("dense.json" if dense else "baseline.json")).write_text(
        json.dumps(dict(seconds=duration, ms=samples, idle=idle))
    )
    assert p95 <= 100 and max(samples) <= 500


def functional(d, cmd, run, dump, rows):
    ids = {r["name"]: r["id"] for r in rows if r["type"] == "Node"}
    counts = Counter((r["node"], r["direction"]) for r in rows if r["type"] == "Port")
    heights = {
        str(n): 60 + 24 * max(counts[n, "input"], counts[n, "output"])
        for n in ids.values()
    }
    for (a, (x, y)), (b, (u, v)) in combinations(d.view["positions"].items(), 2):
        assert abs(x - u) >= 362 or y + heights[a] <= v or v + heights[b] <= y, (a, b)
    print("no initial overlap")
    d.capture("overview")
    d.resize(2560, 1440)
    d.capture("desktop")
    d.resize(3840, 2160)
    d.capture("large")
    err = []
    for i in range(10):
        x, y = 1300 + 60 * i, 900 + 24 * i
        d.pointer("move", (x, y))
        for event in ["wheel 1", "wheel -1"]:
            s, a, b = d.view["camera"]
            d.send(event)
            z, c, e = d.view["camera"]
            if i == 0 and event == "wheel 1":
                d.capture("zoom")
            assert z != s
            err.append(math.hypot((x - a) * z / s + c - x, (y - b) * z / s + e - y))
        before = d.view["positions"]
        d.send("hstart -15")
        assert d.view["camera"] == [z, c - 15, e]
        d.send("hstart 15")
        d.send("hwheel -1")
        scale, left, top = d.view["camera"]
        assert scale == z and left < c and top == e
        d.send("hwheel 1")
        assert abs(d.view["camera"][1] - c) < 0.01 and d.view["positions"] == before
        d.pointer("pan", (x, y))
        d.pointer("move", (x + 5, y + 3))
        d.pointer("end", (x + 5, y + 3))
        _, cx, cy = d.view["camera"]
        assert abs(cx - c - 5) < 0.1 and abs(cy - e - 3) < 0.1
    d.capture("pan")
    print("max zoom anchor error", max(err))
    assert max(err) <= 2
    d.send("fit")
    initial = d.view["positions"]
    group = [ids[f"app{i}"] for i in range(3)]
    for n in group:
        pt = d.point(n)
        d.pointer("add", pt)
        d.pointer("unadd", pt)
    assert set(d.view["selected"]) == set(group), d.view
    pt = d.point(group[0])
    d.pointer("down", pt)
    d.pointer("move", (pt[0] + 200, pt[1] + 10))
    d.send("escape")
    d.pointer("up", (pt[0] + 200, pt[1] + 10))
    assert initial == d.view["positions"]
    scale = d.view["camera"][0]
    d.pointer("down", pt)
    d.pointer("move", (pt[0] + 165, pt[1] + 20))
    d.pointer("up", (pt[0] + 165, pt[1] + 20))
    moved = d.view["positions"]
    errors = []

    def check_positions(expected):
        errors.extend(math.dist(v, d.view["positions"][k]) for k, v in expected.items())
        assert max(errors) <= 1

    check_positions(
        {
            k: ([x + 165 / scale, y + 20 / scale] if int(k) in group else [x, y])
            for k, (x, y) in initial.items()
        }
    )
    d.capture("group")
    d.send("undo")
    check_positions(initial)
    d.send("redo")
    check_positions(moved)
    d.resize(1920, 1080)
    check_positions(moved)
    d.send("fit")
    extra = fixture.m0["EXTRA"]
    for cycle in range(5):
        for step, action in enumerate(
            [
                lambda: cmd("+"),
                lambda: run("pw-link", "-r", fixture.REMOTE, *extra),
                lambda: cmd("="),
                lambda: run("pw-link", "-r", fixture.REMOTE, "-d", *extra),
                lambda: cmd("-"),
            ],
            1,
        ):
            rev = d.view["revision"]
            action()
            fixture.verify(run, dump, step)
            deadline = time.monotonic() + 2
            while time.monotonic() < deadline:
                d.send("frame")
                v = d.view
                if (
                    v["revision"] > rev
                    and len(v["positions"]) == 22 + int(step != 5)
                    and v["links"] == 16 + int(step in [2, 3])
                ):
                    break
            else:
                raise AssertionError(step)
            check_positions(moved)
            if cycle == 0 and step in (2, 5):
                d.send("fit")
                d.capture("arrival" if step == 2 else "restored")
    print("25 changes: largest position error", max(errors))
    d.send("escape")
    d.send("reset")
    d.send("frame")
    d.pointer("move", d.point(ids["capture"], 362, 62))
    aux = d.view["hover"]
    peers = [r["input_port"] for r in rows if r.get("output_port") == aux]
    assert len(peers) == 2 and set(d.view["highlighted"]) == {aux, *peers}, peers
    print("AUX0", aux, "to", peers)
    d.capture("fanout")
    d.pointer("down", d.point(ids["games_sink"], 0, 62))
    d.pointer("up", d.point(ids["games_sink"], 0, 62))
    d.send("frame")
    assert d.view["port"] is not None
    d.capture("inspector")
    games = d.view["port"]
    inputs = [r["output_port"] for r in rows if r.get("input_port") == games]
    assert len(inputs) == 2 and set(d.view["highlighted"]) == {games, *inputs}
    print("Games left", games, "from", inputs)
    # Follow the first observed wire from the Games inspector.
    for action in ("down", "up"):
        d.pointer(action, (1710, 651))
    d.send("frame")
    assert d.view["port"] in inputs, d.view
    d.send("escape")
    d.send("find")
    d.send("text Test endpoint")
    d.send("frame")
    assert d.view["query"] == "Test endpoint", d.view
    d.capture("search")
    d.send("enter")
    d.send("frame")
    assert d.view["selected"] and not d.view["search"]
    d.capture("focused")
    assert d.view["selected"] == [ids["capture"]]
    d.send("find")
    d.send("frame")
    # Second result in the fixed 1920x1080 search panel.
    for action in ["down", "up"]:
        d.pointer(action, (1720, 237))
    d.send("frame")
    assert d.view["selected"] == [ids["null_sink"]], d.view
    d.send("find")
    d.send("text xyz-no-such-object")
    d.send("enter")
    assert d.view["search"] and d.view["selected"] == [ids["null_sink"]]
    d.send("escape")
    d.send("escape")
    checked = set()
    for node in ids.values():
        d.send("frame")
        d.send("fit")
        header = d.point(node)
        for action in ("down", "up"):
            d.pointer(action, header)
        d.send("frame")
        assert d.view["selected"] == [node]
        d.send("enter")
        d.send("actual")
        assert d.view["camera"][0] == 1
        for direction, x in [("input", 0), ("output", 362)]:
            ports = [
                r
                for r in rows
                if r["type"] == "Port"
                and r["node"] == node
                and r["direction"] == direction
            ]
            for i, port in enumerate(
                sorted(ports, key=lambda r: (r["local_id"], r["id"]))
            ):
                d.pointer("move", d.point(node, x, 62 + 24 * i))
                assert d.view["hover"] == port["id"], (node, port, d.view)
                checked.add(port["id"])
        d.send("escape")
    print("distinct 100% port hits", len(checked))
    assert len(checked) == 87
    d.send("frame")
    d.send("escape")
    d.send("fit")
    d.send("frame")
    assert rows == fixture.verify(run, dump, 0)


def main(stack, mode):
    screen = fixture.display(stack)
    proc, cmd, run, start, dump, root, env, diag = fixture.server(stack)
    rows = fixture.verify(run, dump, 0)
    cmd("a")
    d = Driver(start, screen, env, root / fixture.REMOTE, mode == "dense")
    if mode == "check":
        functional(d, cmd, run, dump, rows)
    else:
        d.resize(3840, 2160)
        benchmark(d, mode == "dense")
    d.close()
    events = [(op, t) for op, _, t in cmd("a") if t != "Client"]
    expected = Counter(
        {(op, t): n for op in "+-" for t, n in [("Node", 5), ("Port", 20), ("Link", 5)]}
    )
    assert Counter(events) == (expected if mode == "check" else Counter()), events
    assert fixture.verify(run, dump, 0) == rows
    print("PASS", mode)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions required")
    parser = argparse.ArgumentParser()
    parser.add_argument("mode", choices=["check", "baseline", "dense"])
    with ExitStack() as stack:
        main(stack, parser.parse_args().mode)
