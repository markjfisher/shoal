"""Real egui gestures and private, safety-muted PipeWire workers only."""

from contextlib import ExitStack
from pathlib import Path
import json, sys, time, subprocess as sp
from c4 import Fixture, worker, voice, stereo, matrix, studio

sys.path.insert(0, str(Path("tests/m1").resolve()))
from patch import Panel, it, f as qa

it.OUT = Path("target/d2")
it.OUT.mkdir(exist_ok=True)


class Editor(Panel):
    def button(self, key):
        super().button(key)
        if key in (
            "new_rack",
            "mixer_ports",
            "advanced",
            "less_in",
            "less_out",
            "drop_rows",
            "keep_rows",
            "rack-edit",
            "rack-stop",
            "rack-remove",
            "rack_activate",
            "rack-restart",
        ):
            # Allow the new egui modal to finish its opening animation.
            time.sleep(0.24)
            self.send("frame")

    def wait(self, condition):
        t = time.monotonic()
        while time.monotonic() - t < 3:
            self.send("frame")
            if condition(self.view):
                return
        raise AssertionError(
            [
                self.view[k]
                for k in [
                    "phase",
                    "buttons",
                    "notice",
                    "result",
                    "submitted",
                    "disabled",
                ]
            ]
        )

    def text(self, key, value):
        self.send("move 70 60")
        self.send("frame")
        self.button(key)
        self.send("all")
        self.send("text " + value)

    def action(self, button):
        seq = self.view["submitted"]
        self.button(button)
        self.wait(lambda v: v["completed"] == seq + 1)
        assert not self.view["patching"] or not self.view["pending"]
        print(button, self.view["result"][0][:90])

    def shot(self, name):
        self.send("move 90 45")
        self.capture(name)

    def apply(self):
        self.send("frame")
        assert "apply_boundary" not in self.view["disabled"], self.view["disabled"]
        self.action("apply_boundary")


def setup(stack, empty=False):
    f = Fixture(stack)
    if empty:
        f.session.unlink()
        f.run(f.base[0], "--import", "tests/m3/sessions/empty.json", "studio")
    it.CLI = f.base[0]
    f.service()

    def launch():
        return Editor(
            lambda *args: f.start(*args, "--session", f.base[-1], "--attach"),
            qa.display(stack),
            f.env,
            f.socket,
        )

    d = launch()
    d.button("rack_enable")
    d.wait(lambda v: v["patching"])
    return f, d, launch


def build(stack):
    f, d, launch = setup(stack, True)

    def doc():
        return json.loads(f.session.read_text())

    for i, name in enumerate(["Voice", "Music", "Main mix"]):
        d.button("new_rack")
        d.text("rack_name", name)
        if i == 0:
            d.button("mono")
        if i == 2:
            d.button("custom")
            d.button("more_in")
            d.button("advanced")
            for n, label in enumerate(["Aux A", "Program", "Aux B"]):
                d.text(f"in_label{n}", label)
                if n != 1:
                    d.text(f"in_channel{n}", "AUX0")
            d.text("out_label0", "Speakers")
            d.text("out_label1", "Cue")
        d.shot("create" + str(i))
        d.apply()
        d.wait(lambda v: len(v["racks"]["workers"]) == i + 1)
        assert doc()["racks"][-1]["name"] == name
        d.button("rack_back")
    assert not doc()["routes"]
    d.button("rack_activate")
    d.shot("activation")
    d.apply()
    s = f.wait(lambda s: all(w["binding"] for w in s["muted_workers"]))
    d.wait(lambda v: v["ports"] == 98)
    d.button("rack2")
    d.shot("active")
    f.check(s)
    before = [(w["pid"], w["binding"]) for w in s["muted_workers"]]
    assert [
        (len(r["plan"]["inputs"]), len(r["plan"]["outputs"])) for r in doc()["racks"]
    ] == [(1, 1), (2, 2), (3, 2)]
    assert all(
        o["mute"] and bool(o["sends"]) == (index < 2)
        for index, r in enumerate(doc()["racks"])
        for o in r["plan"]["outputs"]
    )
    ids = [b["node"]["id"] for _, b in before]
    mono, music, mix = ids

    def move(node, dx, dy):
        pt = d.point(node)
        end = pt[0] + dx, pt[1] + dy
        for op, p in [("down", pt), ("move", end), ("up", end)]:
            d.pointer(op, p)
        d.send("frame")

    move(mix, 15, 5)
    assert d.view["session"]["dirty"], d.view["session"]
    d.send("save")
    d.wait(lambda v: not v["session"]["dirty"])
    assert all(n["position"] for n in doc()["nodes"] if "rack" in n["selector"])
    sp.run(
        ["swaymsg", "output HEADLESS-1 mode 2560x1440"],
        env=d.screen,
        check=True,
        stdout=sp.DEVNULL,
    )
    d.wait(lambda v: v["size"][0] == 2094)
    d.send("fit")
    d.pairing(True)

    def connect(a, x, b, y, count, shot=None):
        d.send("fit")
        assert d.view["camera"][0] >= 20 / 24, d.view["camera"]
        start = d.drag(d.point(a, 362, 62 + 24 * x), d.point(b, 0, 62 + 24 * y), shot)
        d.finish(start)
        print("patch", count, d.view["result"])
        d.wait(lambda v: len(v["owned"]) == count)
        f.check(f.settled(count))

    from lab import by

    games = next(
        k
        for k, o in by(f.dump(), "Node").items()
        if o["props"]["node.name"] == "games_sink"
    )
    connect(games, 0, music, 0, 2, "pair")
    connect(games, 0, music, 1, 3)
    connect(music, 0, mix, 2, 4)
    connect(music, 1, mix, 2, 5)
    connect(music, 0, mix, 0, 6)
    connect(mono, 0, mix, 1, 7)
    s = f.settled(7)
    plans = [r["plan"] for r in doc()["racks"]]

    def machine(p):
        return "port-" + p["port"]["id"].replace("-", "")

    music_l, music_r = [machine(o) for o in plans[1]["outputs"]]
    first, program, last = [machine(i) for i in plans[2]["inputs"]]
    assert [(r["output"]["port"], r["input"]["port"]) for r in doc()["routes"]] == [
        ("monitor_FL", machine(plans[1]["inputs"][0])),
        ("monitor_FR", machine(plans[1]["inputs"][1])),
        ("monitor_FL", machine(plans[1]["inputs"][1])),
        (music_l, last),
        (music_r, last),
        (music_l, first),
        (machine(plans[0]["outputs"][0]), program),
    ]
    rev = doc()["revision"]
    d.send("find")
    d.send("frame")
    d.send("text Main mix")
    d.send("enter")
    d.wait(lambda v: "rack-edit" in v["buttons"])
    d.button("rack-edit")
    d.button("advanced")
    d.text("rack_name", "Monitor mix")
    d.text("in_label2", "Return")
    d.shot("rename")
    d.apply()
    d.wait(lambda v: "Monitor mix" in v["racks"]["labels"].values())
    d.shot("patched")
    latest = f.wait()
    assert latest["links"] == s["links"] and before == [
        (w["pid"], w["binding"]) for w in latest["muted_workers"]
    ]
    assert doc()["revision"] == rev + 1
    d.button("rack_back")
    d.button("rack1")
    d.send("frame")
    key = s["routes"][0]["links"][0]["token"]["id"]
    d.button(f"rack_link{key}")
    d.action("remove")
    s = f.settled(6)
    assert (
        len(doc()["routes"]) == 6
        and s["routes"][0]["intent"]["input"]["channel"] == "FR"
    )
    saved = doc()
    export = f.root / "export.json"
    d.send("export")
    d.text("path", str(export))
    d.send("frame")
    d.shot("export")
    d.button("export_saved")
    d.send("frame")
    assert json.loads(export.read_text()) == saved
    d.button("session_close")
    f.run(it.CLI, "--import", export, "copy")
    clone = json.loads(f.session.with_name("copy.json").read_text())
    assert clone["uuid"] != saved["uuid"]
    for field in ("nodes", "routes", "racks", "bookmarks"):
        assert clone[field] == saved[field]
    d.close()
    f.stop()
    f.base[-1] = "copy"
    f.session = f.session.with_name("copy.json")
    inactive = f.service()
    assert len(inactive["links"]) == 16
    d = launch()
    d.button("rack_enable")
    d.button("rack_activate")
    d.apply()
    s = f.settled(6)
    d.wait(lambda v: len(v["owned"]) == 6)
    f.check(s)
    for w in s["muted_workers"]:
        pos = next(n["position"] for n in saved["nodes"] if n["key"] == w["id"])
        assert d.view["positions"][str(w["binding"]["node"]["id"])] == pos
    d.button("rack2")
    d.shot("reopened")
    d.close()
    f.stop()
    print("PASS build")


def recovery(stack):
    f, d, launch = setup(stack)
    viewer = launch()

    def compare(s, n):
        f.check(s)
        for win in [d, viewer]:
            win.wait(
                lambda v: v["links"] == n
                and v["racks"]["routes"] == s["routes"]
                and all(
                    a["binding"] == b["binding"] and a["state"] == b["state"]
                    for a, b in zip(
                        v["racks"]["workers"], s["muted_workers"], strict=True
                    )
                )
            )
            assert win.view["patching"] == (win is d)

    compare(f.wait(), 16)
    viewer.button("rack2")
    d.button("rack_activate")
    d.apply()
    s = f.settled(3)
    compare(s, 19)
    sp.run(
        ["swaymsg", "output HEADLESS-1 mode 3840x2160"],
        env=d.screen,
        check=True,
        stdout=sp.DEVNULL,
    )
    d.wait(lambda v: v["size"][0] == 3374)
    d.button("rack2")

    def route(op):
        d.button("routes")
        d.send("frame")
        d.send("move 460 610")
        d.send("wheel -20")
        time.sleep(0.32)
        d.shot("routes" + op)
        d.action(op)
        d.button("routes")

    route("pause5")
    d.button("rack-stop")
    d.shot("review-stop")
    d.apply()
    compare(f.gone(), 17)
    d.shot("stopped")
    siblings = [worker(s, k)["binding"] for k in (stereo, voice)]

    def restore():
        assert f.audit().count(("-", "Link")) >= 1
        d.button("rack-restart")
        start = time.monotonic()
        d.apply()
        v = f.settled(2)
        elapsed = (time.monotonic() - start) * 1000
        compare(v, 18)
        assert f.audit() == [("+", "Link")] and elapsed < 2000
        assert [worker(v, k)["binding"] for k in (stereo, voice)] == siblings
        assert f.route(v, "mix")["state"] == "paused"
        print("restored one ms", round(elapsed, 2))
        return v

    s = restore()
    d.button("rack_pin2")
    d.shot("recovery")
    route("resume5")
    compare(f.settled(3), 19)
    route("pause5")
    f.audit()
    s = f.settled(3)
    for i in range(5):
        prev = worker(s)["generation"]
        v = f.crash(s)
        compare(v, 17)
        if not i:
            viewer.shot("quarantine")
        s = restore()
        assert worker(s)["generation"] > prev
    route("resume5")
    s = f.settled(3)
    compare(s, 19)
    d.send("fit")
    d.send("frame")
    d.pointer("down", (8, 80))
    d.pointer("move", (3420, 2020))
    d.pointer("up", (3420, 2020))
    d.pointer("right", (8, 80))
    d.pointer("release", (8, 80))
    d.button("links")
    d.send("frame")
    assert len(d.view["selected_links"]) == 19
    assert f.audit() == [("+", "Link")]
    seq = d.view["submitted"]
    d.send("delete")
    d.shot("mixed")
    assert seq == d.view["submitted"] and not d.view["modal"] and not f.audit()
    compare(s, 19)
    d.close()
    viewer.close()
    f.stop()
    print("PASS recovery")


def shapes(stack):
    f, d, _ = setup(stack, True)

    def current():
        return json.loads(f.session.read_text())["racks"][0]

    d.button("new_rack")
    d.button("cancel_boundary")
    assert not f.wait()["muted_workers"]
    d.button("new_rack")
    d.text("rack_name", "Split")
    d.button("mono")
    d.button("advanced")
    d.button("add_out")
    d.apply()
    d.wait(lambda v: len(v["racks"]["workers"]) == 1)
    first = current()
    key = first["plan"]["id"]
    d.button("rack_activate")
    d.apply()
    s = f.bound(key)
    d.wait(lambda v: v["ports"] == 90)
    d.shot("split")
    before = f.session.read_bytes()
    old = f.call("rack-preview")["expect"]
    d.button("rack-stop")
    f.cmd("+")
    f.wait(lambda s: len(s["nodes"]) == 24)
    d.wait(lambda v: "apply_boundary" in v["disabled"])
    d.shot("stale")
    d.button("cancel_boundary")
    f.edit("rack-stop", key, expect=old, allow=(3,))
    f.cmd("-")
    f.wait(lambda s: len(s["nodes"]) == 23)
    d.wait(lambda v: v["ports"] == 90)
    f.audit()
    from copy import deepcopy

    invalid = deepcopy(first)
    invalid["plan"]["outputs"].pop()
    f.edit("rack-edit", json.dumps(invalid), allow=(2,))
    f.edit("rack-remove", key, allow=(2,))
    invalid = deepcopy(first)
    invalid["plan"]["outputs"][0]["mute"] = False
    f.edit("rack-edit", json.dumps(invalid), allow=(2,))
    assert before == f.session.read_bytes() and not f.audit()
    assert worker(s, key)["binding"] == worker(f.wait(), key)["binding"]
    d.button("rack-stop")
    d.apply()
    d.wait(lambda v: v["ports"] == 87)
    d.button("rack-edit")
    d.button("advanced")
    d.button("add_in")
    d.text("in_channel1", "AUX4")
    d.button("in_up1")
    d.button("out_remove1")
    d.shot("reshape")
    d.apply()
    next_plan = current()["plan"]
    assert (
        next_plan["id"] == key
        and len(next_plan["inputs"]) == 2
        and len(next_plan["outputs"]) == 1
    )
    assert (
        next_plan["inputs"][1] == first["plan"]["inputs"][0]
        and next_plan["outputs"][0] == first["plan"]["outputs"][0]
    )
    d.button("rack-restart")
    d.apply()
    v = f.bound(key)
    assert worker(s, key)["binding"]["serial"] != worker(v, key)["binding"]["serial"]
    d.wait(lambda v: v["ports"] == 90)
    d.button("rack-stop")
    d.apply()
    d.wait(lambda v: v["ports"] == 87)
    d.button("rack-edit")
    d.button("advanced")
    d.text("in_channel0", "AUX7")
    d.apply()
    changed = current()["plan"]
    assert changed["inputs"][0]["port"]["id"] != next_plan["inputs"][0]["port"]["id"]
    assert changed["inputs"][1] == next_plan["inputs"][1]
    d.button("rack-remove")
    d.shot("remove")
    d.apply()
    assert not f.wait()["muted_workers"]
    d.close()
    f.stop()
    print("PASS shapes")


def guards(stack):
    f, d, _ = setup(stack)
    f.edit("activate")
    s = f.settled(3)
    f.audit()
    before = f.session.read_bytes()
    f.edit("rack-remove", matrix, allow=(2,))
    from copy import deepcopy

    src = worker(s, voice)["binding"]
    dst = worker(s)["binding"]
    forged = dict(src["ports"][1][1])
    forged["binding"] += 1
    leg = dict(
        pair=[[src["node"], forged], [dst["node"], dst["ports"][0][1]]],
        existing=None,
        contributors=[],
        label="unverified",
    )
    denied = f.edit(
        "patch", json.dumps(dict(remove=False, stereo=False, legs=[leg])), allow=(2,)
    )
    assert "changed port" in denied["message"], denied
    bad = deepcopy(studio["racks"][-1])
    bad["plan"]["inputs"].pop()
    f.edit("rack-edit", json.dumps(bad), allow=(2,))
    assert not f.audit() and f.session.read_bytes() == before
    f.check(s)
    d.wait(lambda v: v["links"] == 19)
    d.button("rack2")
    f.link(src["ports"][1][1]["id"], dst["ports"][0][1]["id"])
    d.wait(lambda v: v["links"] == 20)
    d.button("rack-stop")
    d.shot("foreign")
    d.button("cancel_boundary")
    f.edit("rack-stop", matrix, allow=(2,))
    assert len(f.links()) == 20
    f.link("-d", src["ports"][1][1]["id"], dst["ports"][0][1]["id"])
    d.wait(lambda v: v["links"] == 19)
    f.edit("rack-stop", matrix, "--release")
    f.gone()
    d.wait(lambda v: v["links"] == 17)
    d.button("rack-remove")
    d.wait(lambda v: "apply_boundary" in v["disabled"])
    d.shot("blocked")
    d.button("cancel_boundary")
    f.edit("rack-remove", matrix, allow=(2,))
    f.edit("rack-edit", json.dumps(bad), allow=(2,))
    assert f.session.read_bytes() == before
    d.close()
    f.stop()
    print("PASS references")


def nonadjacent(stack):
    f, d, _ = setup(stack, True)
    d.button("new_rack")
    d.text("rack_name", "Three inputs")
    d.button("advanced")
    d.button("add_in")
    d.button("in_up2")
    d.apply()
    d.button("rack_activate")
    d.apply()
    s = f.wait(lambda s: s["muted_workers"][0]["binding"])
    b = s["muted_workers"][0]["binding"]
    d.wait(lambda v: v["ports"] == 92)
    from lab import by

    games = next(
        k
        for k, o in by(f.dump(), "Node").items()
        if o["props"]["node.name"] == "games_sink"
    )
    sp.run(
        ["swaymsg", "output HEADLESS-1 mode 2560x1440"],
        env=d.screen,
        check=True,
        stdout=sp.DEVNULL,
    )
    d.wait(lambda v: v["size"][0] == 2094)
    d.send("fit")
    d.pairing(True)
    d.finish(d.drag(d.point(games, 362, 62), d.point(b["node"]["id"], 0, 62), "spaced"))
    s = f.settled(2)
    assert [r["pair"][1][1] for r in s["routes"]] == [b["ports"][i][1] for i in (0, 2)]
    d.close()
    f.stop()
    print("PASS non-adjacent stereo")


if __name__ == "__main__":
    for case in sys.argv[1:] or [
        "build",
        "shapes",
        "guards",
        "nonadjacent",
        "recovery",
    ]:
        with ExitStack() as stack:
            globals()[case](stack)
