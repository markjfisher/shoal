"""Subrack creation and boundary editing in a private Wayland session."""

from studio import ExitStack, Fixture, Editor, it, launch, qa, resize
import json
import time

with ExitStack() as stack:
    f = Fixture(stack)
    f.env["SHOAL_PLUGIN_CONFIG_HOME"] = str(f.root / "profile")
    f.session.unlink()
    f.run(f.base[0], "--import", "tests/m4/empty.json", "studio")
    it.CLI = f.base[0]
    launch(f)
    d = Editor(lambda *args: f.start(*args, "--session", f.base[-1], "--attach"),
               qa.display(stack), f.env, f.socket)
    resize(d, 1600, 900)

    def doc():
        return json.loads(f.session.read_bytes())

    def graph():
        return doc()["chains"][0]["network"]

    def edit(key):
        revision = doc()["revision"]
        d.action(key)
        d.wait(lambda v: not v["pending"] and doc()["revision"] == revision + 1)

    def dialog(button):
        d.button(button)
        time.sleep(0.25)
        d.wait(lambda v: "apply_ports" in v["buttons"])
        assert d.view["buttons"]["apply_ports"][1] == d.view["buttons"]["cancel_ports"][1]

    d.button("rack_enable")
    d.wait(lambda v: v["patching"])
    d.button("new_rack")
    d.text("rack_name", "Pads")
    d.button("mono")
    d.apply()
    d.button("rack_back")
    d.button("definition0")
    d.button("inspect_open")
    d.button("tab_graph")
    d.send("frame")
    if "modular" in d.view["buttons"]:
        edit("modular")
    before = doc()
    dialog("child_add")
    d.shot("new-subrack")
    d.button("cancel_ports")
    assert doc() == before
    dialog("child_add")
    d.text("rack_name", "Blend")
    edit("apply_ports")
    assert graph()["nodes"][-1]["name"] == "Blend"
    d.button("child_open")
    dialog("child_ports")
    assert "apply_ports" in d.view["disabled"]
    d.shot("subrack-ports")
    d.button("add_Audio inputs_2")
    d.send("frame")
    d.text("rack_name", "Sidechain")
    edit("apply_ports")
    assert graph()["nodes"][-1]["name"] == "Sidechain"
    assert "parent_scope" in d.view["buttons"]
    child = graph()["nodes"][-1]["kind"]["rack"]
    assert [x["channel"] for x in child["inputs"][1:]] == ["FL", "FR"]
    assert doc()["racks"] == before["racks"]
    d.button("internal_fit")
    d.send("frame")
    x = d.view["buttons"]["src0_0"]
    y = d.view["buttons"]["dst1_0"]
    rev = doc()["revision"]
    for op, pos in [("move", x), ("down", x), ("move", y), ("up", y)]:
        d.pointer(op, pos)
    d.wait(lambda v: doc()["revision"] == rev + 1 and not v["pending"])
    wired = doc()
    dialog("child_ports")
    d.button("remove_Audio inputs_0")
    d.send("frame")
    assert "apply_ports" in d.view["disabled"]
    d.shot("subrack-connected")
    d.button("cancel_ports")
    assert doc() == wired
    edit("graph_undo")
    d.button("parent_scope")
    d.send("frame")
    assert "dst1_2" in d.view["buttons"]
    dialog("manage_child")
    d.send("escape")
    d.wait(lambda v: "apply_ports" not in v["buttons"])
    edit("graph_undo")
    assert graph()["nodes"][-1]["name"] == "Blend"
    edit("graph_undo")
    assert doc()["chains"] == before["chains"]
    assert doc()["racks"] == before["racks"]
    d.close()
    f.stop()
    print("PASS subrack create, cancel, rename inside, parent edit, Escape and undo")
