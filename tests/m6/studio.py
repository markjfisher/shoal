"""Real Wayland rack construction. Only private fixtures."""

import sys, json, time
from pathlib import Path

sys.path.insert(0, "tests/m5")
from mixed import Fixture, Editor, it, qa, launch, uri, bundle, resize, ExitStack

it.OUT = Path("target/m6")
it.OUT.mkdir(exist_ok=True)


def check(stack, old=False):
    f = Fixture(stack)
    f.env["SHOAL_PLUGIN_CONFIG_HOME"] = str(f.root / "profile")
    f.env.pop("LV2_PATH", None)
    f.session.unlink()
    f.run(
        f.base[0],
        "--import",
        "target/m5/mixed.json" if old else "tests/m4/empty.json",
        "studio",
    )
    it.CLI = f.base[0]

    def disk():
        return json.loads(f.session.read_text())

    def graph():
        return disk()["chains"][0]["network"]

    def window():
        d = Editor(
            lambda *args: f.start(*args, "--session", f.base[-1], "--attach"),
            qa.display(stack),
            f.env,
            f.socket,
        )
        resize(d, 1920, 1080)
        d.button("rack_enable")
        d.wait(lambda v: v["patching"])
        return d

    if old:
        f.env["LV2_PATH"] = str(bundle.parent)
    launch(f)
    f.audit()
    d = window()

    def edit(k):
        b = disk()["revision"]
        d.action(k)
        assert disk()["revision"] == b + 1, (k, d.view["result"])
        d.wait(lambda v: not v["pending"] and v.get("plugin_feedback"))

    def drag(a, b):
        def at(k):
            x, y = d.view["buttons"][k]
            d.pointer("move", (x, y))

        at(a)
        d.pointer("down", d.view["buttons"][a])
        at(b)
        d.pointer("up", d.view["buttons"][b])

    def link(a, b):
        rev = disk()["revision"]
        drag(a, b)
        d.wait(lambda v: disk()["revision"] == rev + 1 and not v["pending"])

    def number(k, x):
        rev = disk()["revision"]
        d.text(k, str(x))
        d.send("enter")
        d.wait(lambda v: disk()["revision"] == rev + 1 and not v["pending"])

    if not old:
        d.button("new_rack")
        d.text("rack_name", "Voice")
        d.button("mono")
        d.apply()
        d.button("rack_back")
    d.shot("legacy" if old else "system")
    assert "definition0" in d.view["buttons"] and len(d.view["positions"]) == 22
    if old:
        d.button("open_rack0")
    else:
        d.button("definition0")
        d.button("inspect_open")
    d.button("tab_graph")
    saved = disk()
    edit("modular")
    assert json.loads(f.session.with_suffix(".previous.json").read_text()) == saved
    if old:
        assert [x["id"] for x in disk()["chains"][0]["processors"]] == [
            x["id"] for x in saved["chains"][0]["processors"]
        ]
        d.shot("migrated")
        d.close()
        f.stop()
        print("PASS schema 4")
        return
    if not old:
        assert "map_returns" not in d.view["buttons"]
        assert disk()["racks"][0]["plan"]["outputs"][0]["sends"]
        for label in ["amp_mono", uri]:
            d.button("wire0")
            d.button("plugin_add")
            if label == uri:
                d.text("plugin_folder", str(bundle))
                d.action("add_lv2")
                d.wait(lambda v: not v["racks"]["studio"]["scanning"])
            d.text("plugin_search", "RNNoise" if label == uri else label)
            d.wait(lambda v: "pick_" + label in v["buttons"])
            d.button("pick_" + label)
            edit("plugin_insert")
    d.button("tab_processors")
    d.button("expand1")
    number("inline1_9", 70)
    assert (
        abs(
            disk()["chains"][0]["processors"][1]["controls"][uri + ":vad_threshold"]
            - 0.7
        )
        < 1e-6
    )
    d.button("expand1")
    d.button("tab_graph")
    d.button("internal_fit")
    d.shot("serial")
    d.button("wire0")
    edit("add_gain")
    number("gain", 2)
    d.button("rename")
    d.text("rename_field", "Body")
    edit("rename_apply")
    edit("add_gain")
    number("gain", 0.5)
    d.button("rename")
    d.text("rename_field", "Presence")
    edit("rename_apply")
    d.button("internal_fit")
    d.shot("branch")
    link("src2_0", "dst4_0")
    link("src4_0", "dst5_0")
    rev = disk()
    count = d.view["submitted"]
    for a, b in [("src4_0", "dst5_0"), ("src4_0", "src3_0"), ("src4_0", "dst2_0")]:
        drag(a, b)
    d.send("frame")
    assert disk() == rev and d.view["submitted"] == count
    d.button("sends")
    number("weight0", 0.75)
    number("weight5", 0.25)
    d.shot("sends")
    buttons = d.view["buttons"]
    for i in range(6):
        ys = [buttons[f"{key}{i}"][1] for key in ("send_path", "weight", "send_disconnect")]
        assert max(ys) - min(ys) <= 1, (i, ys)
        assert buttons[f"weight{i}"][0] == buttons["weight0"][0]
    d.button("sends")
    d.button("child_add")
    d.shot("ports")
    d.button("cancel_ports")
    d.button("node3")
    for key in ["add", "unadd"]:
        d.pointer(key, d.view["buttons"]["node4"])
    d.button("group")
    d.text("group_name", "Blend")
    d.shot("review")
    base = graph()
    rack = disk()["racks"][0]["plan"]["id"]

    def worker():
        return f.call("status")["studio"]["runners"][rack]

    running = worker()
    edit("group_apply")
    assert worker() == running
    child = graph()["nodes"][2]["kind"]["rack"]
    assert child["nodes"][:2] == base["nodes"][2:]
    assert [x["weight"] for x in child["cables"] if x["weight"] != 1] == [0.75, 0.25]
    d.button("internal_fit")
    d.shot("collapsed")
    d.button("library_save")
    d.wait(lambda v: "lib_commit" in v["buttons"] and "lib_commit" not in v["disabled"])
    d.button("lib_commit")
    d.wait(lambda v: "lib_insert" in v["buttons"])
    d.shot("rack-library")
    d.button("lib_close")
    time.sleep(0.25)
    d.button("child_expand")
    d.shot("expanded")
    d.button("child_open")
    d.shot("child")
    d.button("parent_scope")
    d.button("child_expand")
    edit("ungroup")
    assert worker() == running
    edit("graph_undo")
    d.button("node3")
    old_graph = graph()
    d.button("rack_library")
    d.wait(lambda v: "lib_insert" in v["buttons"])
    time.sleep(0.25)
    d.send("frame")
    edit("lib_insert")
    assert graph()["nodes"][:3] == old_graph["nodes"]
    assert child["id"] != graph()["nodes"][-1]["id"]
    edit("graph_undo")
    edit("graph_redo")
    d.button("internal_fit")
    link("src2_0", "dst4_0")
    link("src4_0", "dst5_0")
    d.shot("copies")
    d.button("node4")
    d.button("child_open")
    d.button("node1")
    number("gain", 3)
    d.button("parent_scope")
    assert graph()["nodes"][2]["kind"]["rack"] == child
    assert graph()["nodes"][3]["kind"]["rack"]["nodes"][0]["kind"]["gain"] == 3
    assert worker() == running
    saved = graph()
    d.send("frame")
    x, y = d.view["buttons"]["node4"]
    for k, pt in [("down", (x, y)), ("move", (x, y + 55)), ("up", (x, y + 55))]:
        d.pointer(k, pt)
    assert graph() == saved
    edit("save_positions")
    assert graph()["positions"][graph()["nodes"][-1]["id"]]
    assert worker() == running
    d.button("tab_processors")
    d.button("expand1")
    d.shot("cards")
    d.button("tab_mixer")
    d.shot("mixer")
    d.button("back_graph")
    d.button("rack_back")
    d.button("rack0")
    d.action("duplicate_rack")
    assert disk()["racks"][1]["plan"]["id"] != rack
    assert worker() == running
    d.close()
    f.stop()
    doc = disk()
    out = it.OUT / "Voice.json"
    out.unlink(missing_ok=True)
    f.run(f.base[0], "--export", "studio", out.resolve())
    assert json.loads(out.read_text()) == doc
    f.base[-1] = "returned"
    f.session = f.session.with_name("returned.json")
    f.run(f.base[0], "--import", out.resolve(), "returned")
    assert disk() == dict(doc, uuid=disk()["uuid"], revision=0)
    doc = disk()
    entries = list(f.root.glob("*/shoal/racks/*.json"))
    assert len(entries) == 1
    for entry in entries:
        entry.unlink()
    f.env["SHOAL_TEST_SHIFT_URIDS"] = "1"
    launch(f)
    d = window()
    d.button("open_rack0")
    d.wait(lambda v: v.get("plugin_feedback"))
    resize(d, 3840, 2160)
    d.button("back_graph")
    d.send("scale125")
    d.wait(lambda v: v["scale"] == 1.25)
    d.shot("system4k")
    d.button("open_rack0")
    d.button("node3")
    d.shot("collapsed4k")
    d.button("child_expand")
    d.shot("large")
    d.button("child_open")
    d.shot("child4k")
    d.button("parent_scope")
    d.button("tab_processors")
    d.button("expand1")
    d.shot("cards4k")
    d.button("tab_mixer")
    d.shot("mixer4k")
    assert disk() == doc
    d.close()
    f.stop()
    print("PASS")


if __name__ == "__main__":
    for old in [False, True]:
        with ExitStack() as stack:
            check(stack, old)
