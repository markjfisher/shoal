"""D3a interaction checks. Only the private silence-only manager."""

from contextlib import ExitStack
from pathlib import Path
import json, sys, time
from d2 import setup, it, worker, matrix

it.OUT = Path("target/d3a")
it.OUT.mkdir(exist_ok=True)


def nav(stack):
    f, d, launch = setup(stack)
    viewer = launch()
    viewer.button("open_rack2")
    viewer.wait(lambda v: "back_graph" in v["buttons"])
    assert "mixer_ports" not in viewer.view["buttons"]
    viewer.button("mode")
    viewer.wait(lambda v: v["workspace"] == matrix and "mixer_ports" in v["buttons"])
    viewer.button("mode")
    viewer.wait(lambda v: v["workspace"] == matrix and "mixer_ports" not in v["buttons"])
    viewer.shot("stopped")
    d.button("rack_activate")
    d.apply()
    s = f.settled(3)
    d.wait(lambda v: v["ports"] == 98)
    viewer.wait(lambda v: v["ports"] == 98 and v["workspace"] == matrix)
    d.button("rack2")
    d.send("frame")
    d.shot("graph")
    d.button("inspect_open")
    d.wait(lambda v: "back_graph" in v["buttons"])
    d.shot("mixer")
    d.button("source4")
    d.shot("stage")
    d.button("back_graph")
    d.send("frame")
    node = worker(s)["binding"]["node"]["id"]
    a = d.point(node)
    b = a[0] + 12, a[1] + 5
    for op, pos in [("down", a), ("move", b), ("up", b)]:
        d.pointer(op, pos)
    d.wait(lambda v: v["session"]["dirty"])
    d.shot("moved")
    disk = f.session.read_bytes()
    f.audit()

    def snapshot():
        return [
            d.view[k]
            for k in [
                "camera",
                "selected",
                "positions",
                "session",
                "submitted",
                "selected_links",
                "port",
            ]
        ]

    initial = snapshot()
    for via in ["double", "button"]:
        start = time.monotonic()
        for i in range(25):
            if via == "double":
                pt = d.point(node)
                for _ in range(2):
                    d.pointer("down", pt)
                    d.pointer("up", pt)
            else:
                d.button("inspect_open")
            d.send("frame")
            assert d.view["workspace"] == matrix, (via, i, d.view["buttons"])
            if not i:
                for op in ["delete", "undo", "save", "find", "fit"]:
                    d.send(op)
            d.button("back_graph")
            d.send("frame")
            assert not d.view["workspace"] and initial == snapshot(), (via, i)
        print(via, "25 round trips ms", round((time.monotonic() - start) * 1000, 2))
    latest = f.wait()
    for a, b in zip(latest["muted_workers"], s["muted_workers"], strict=True):
        print("worker fields changed", [k for k in a if a[k] != b[k]])
        assert all(
            a[k] == b[k] for k in ("id", "pid", "generation", "state", "binding")
        )
    assert latest["links"] == s["links"]
    assert disk == f.session.read_bytes() and not f.audit()
    f.check(latest)
    d.close()
    viewer.close()
    f.stop()
    print("PASS navigation")


def resize(d, w, h):
    import subprocess as sp

    sp.run(
        ["swaymsg", f"output HEADLESS-1 mode {w}x{h}"],
        env=d.screen,
        check=True,
        stdout=sp.DEVNULL,
    )
    time.sleep(0.4)
    d.send("frame")


def create(stack):
    f, d, launch = setup(stack, True)

    def doc():
        return json.loads(f.session.read_text())

    f.audit()
    for index, (name, inputs, outputs) in enumerate(
        [
            ("Game mix", 2, 2),
            ("Solo", 1, 1),
            ("Split", 1, 2),
            ("Combine", 2, 1),
            ("Custom", 2, 2),
            ("Monitor mix", 3, 2),
            ("Wide", 64, 64),
        ]
    ):
        d.button("new_rack")
        d.text("rack_name", name)
        if not index:
            d.shot("stereo")
        elif index == 1:
            d.button("mono")
        else:
            d.button("custom")
            if inputs == 1 or outputs == 1:
                d.button("less_in" if inputs == 1 else "less_out")
                d.button("drop_rows")
            if index == 5:
                d.button("more_in")
                d.button("advanced")
                for j in range(3):
                    d.text(f"in_label{j}", "Game" if j != 2 else "Talkback")
                d.text("in_channel0", "FL")
                d.text("in_channel1", "FR")
                d.shot("custom")
                d.button("less_in")
                d.button("keep_rows")
                d.button("mono")
                d.button("custom")
            if index == 6:
                d.text("in_count", "64")
                d.send("enter")
                d.text("out_count", "64")
                d.send("enter")
                d.send("frame")
                d.shot("large")
                assert {"more_in", "more_out"} <= set(d.view["disabled"]), d.view[
                    "disabled"
                ]
        d.apply()
        d.wait(lambda v: "inspect_open" in v["buttons"])
        d.button("rack_back")
        r = doc()["racks"][-1]
        assert r["name"] == name
        p = r["plan"]
        assert (len(p["inputs"]), len(p["outputs"])) == (inputs, outputs)
        for side in ["inputs", "outputs"]:
            pins = [x["port"] for x in p[side]]
            if index == 0:
                assert [(x["label"], x["channel"]) for x in pins] == [
                    ("Left", "FL"),
                    ("Right", "FR"),
                ]
            elif index == 1:
                assert pins[0]["label"] == side[:-1].capitalize()
            elif index == 5 and side == "inputs":
                assert [x["label"] for x in pins] == ["Game", "Game", "Talkback"]
            else:
                assert all(x["channel"] is None for x in pins)
        assert all(
            x["mute"] and bool(x["sends"]) == (index < 3) and x["dry_input"] is None
            for x in p["outputs"]
        )
        assert not doc()["routes"] and not f.audit()
        print("verified", name, inputs, outputs)
    d.button("open_rack6")
    d.send("last_cell")
    d.send("frame")
    d.shot("last")
    assert d.view["mixer_focus"] == {
        "Cell": [p[side][-1]["port"]["id"] for side in ("inputs", "outputs")]
    }
    assert "source63" in d.view["buttons"]
    d.send("escape")
    d.wait(lambda v: v["workspace"] is None)
    d.button("open_rack5")
    f.edit("rack-remove", doc()["racks"][5]["plan"]["id"])
    d.wait(lambda v: v["workspace"] is None and v["notice"])
    d.shot("removed")
    d.close()
    f.stop()
    print("PASS create")

    # Reopen a prepared sparse plan while stopped. No processing edit API.
    from copy import deepcopy
    from uuid import uuid4

    saved = doc()
    wide = saved["racks"][-1]["plan"]
    for n, weight in [(0, 0.0), (63, -0.25)]:
        wide["outputs"][n]["sends"] = [
            dict(source=wide["inputs"][n]["port"]["id"], coefficient=weight)
        ]
    for side in ("inputs", "outputs"):
        invalid = deepcopy(wide)
        extra = deepcopy(invalid[side][-1])
        extra["port"]["id"] = str(uuid4())
        invalid[side].append(extra)
        bad = deepcopy(saved)
        bad["racks"][-1]["plan"] = invalid
        path = f.root / "invalid.json"
        path.write_text(json.dumps(bad))
        import subprocess as sp

        result = sp.run(
            [it.CLI, "--import", path, "excess"], env=f.env, capture_output=True
        )
        assert result.returncode and not f.session.with_name("excess.json").exists()
        print("65", side, "refused", result.stderr.decode().strip()[:120])
    path = f.root / "sparse.json"
    path.write_text(json.dumps(saved))
    f.run(it.CLI, "--import", path, "copy")
    f.base[-1] = "copy"
    f.session = f.session.with_name("copy.json")
    f.service()
    d = launch()
    d.button("open_rack5")
    d.send("last_cell")
    d.send("frame")
    d.shot("sparse")
    assert d.view["mixer_focus"] == {
        "Cell": [wide[side][-1]["port"]["id"] for side in ("inputs", "outputs")]
    }
    assert doc()["racks"] == saved["racks"]
    d.close()
    f.stop()
    print("PASS sparse reopen")


def edges(stack):
    f, d, launch = setup(stack)
    f.edit("activate")
    s = f.settled(3)
    d.wait(lambda v: v["ports"] == 98)
    d.button("rack2")
    d.send("frame")
    node = worker(s)["binding"]["node"]["id"]
    pin = d.point(node, 0, 62)
    for _ in range(2):
        d.click(pin)
    assert (
        not d.view["workspace"]
        and d.view["port"] == worker(s)["binding"]["ports"][0][1]["id"]
    )
    pt = d.point(node)
    for _ in range(2):
        d.pointer("add", pt)
        d.pointer("unadd", pt)
    assert not d.view["workspace"]
    d.pointer("right", pt)
    d.pointer("release", pt)
    d.button("menu_open")
    d.wait(lambda v: v["workspace"] == matrix)
    d.button("source4")
    d.send("frame")
    focus = d.view["mixer_focus"]
    f.crash(s)
    d.wait(lambda v: v["ports"] == 93)
    d.shot("failure")
    assert d.view["workspace"] == matrix
    f.edit("rack-restart", matrix)
    n = f.settled(3)
    assert worker(n)["generation"] > worker(s)["generation"]
    d.wait(lambda v: v["ports"] == 98)
    assert d.view["mixer_focus"] == focus
    d.button("back_graph")
    d.send("frame")
    assert node not in d.view["selected"]
    d.button("inspect_open")
    d.button("mixer_ports")
    d.button("cancel_boundary")
    d.send("frame")
    assert d.view["workspace"] == matrix and not d.view["modal"]
    f.stop()
    d.wait(lambda v: "Disconnected" in v["phase"])
    assert d.view["workspace"] == matrix and not d.view["patching"]
    d.shot("stale")
    d.close()
    print("PASS gesture guards, context, worker loss/replacement, stale snapshot")


def scale(stack):
    f, d, _ = setup(stack, True)
    for width, height in [(3840, 2160), (1920, 1080)]:
        resize(d, width, height)
        for large in [False, True] if width == 3840 else [True]:
            if large and width == 3840:
                for _ in range(2):
                    d.send("larger")
                    time.sleep(0.15)
                    d.send("frame")
            scale = d.view["scale"]
            assert (scale > 1) == large, scale
            label = f"{width}-{scale:.2f}"
            d.button("new_rack")
            d.send("text Headphone mix")
            d.send("frame")
            d.shot("create-" + label)
            d.button("advanced")
            d.text("in_label0", "Left channel from the secondary monitor return")
            d.text("in_label1", "Right channel from the secondary monitor return")
            d.shot("advanced-" + label)
            d.apply()
            d.wait(lambda v: "inspect_open" in v["buttons"])
            d.button("inspect_open")
            d.send("frame")
            d.shot("stereo-" + label)
            d.button("back_graph")
            d.button("rack_back")
    f.stop()
    d.close()
    print("PASS scale")


if __name__ == "__main__":
    for name in sys.argv[1:] or ["create", "edges", "scale", "nav"]:
        with ExitStack() as stack:
            globals()[name](stack)
