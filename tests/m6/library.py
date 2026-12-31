"""Rack library on private Sway and PipeWire. Optional argument is read only."""
from studio import ExitStack, Fixture, Editor, it, launch, qa, resize
import hashlib
import json
import os
from pathlib import Path
import sys
import time

with ExitStack() as stack:
    f = Fixture(stack)
    f.env["SHOAL_PLUGIN_CONFIG_HOME"] = str(f.root / "data")
    shelf = f.root / "data/shoal/racks"
    shelf.mkdir(parents=True)
    if len(sys.argv) == 2:
        raw = Path(sys.argv[1]).read_bytes()
        name = json.loads(raw)["root"]["name"]
        assert name == "Blend"
        (shelf / (hashlib.sha256(name.encode()).hexdigest() + ".json")).write_bytes(raw)
    # Cancel the desktop chooser to exercise the absolute-path fallback.
    zen = f.root / "zenity"
    zen.write_text("#!/bin/sh\nexit 1\n")
    zen.chmod(0o700)
    f.env["PATH"] = str(f.root) + ":" + os.environ["PATH"]
    f.session.unlink()
    f.run(f.base[0], "--import", "tests/m4/empty.json", "studio")
    it.CLI = f.base[0]
    launch(f)
    d = Editor(lambda *args: f.start(*args, "--session", f.base[-1], "--attach"),
               qa.display(stack), f.env, f.socket)
    resize(d, 1600, 900)

    def graph():
        return json.loads(f.session.read_bytes())["chains"][0]["network"]

    def click(key):
        d.wait(lambda v: key in v["buttons"] and key not in v["disabled"])
        time.sleep(0.16)
        d.send("frame")
        d.button(key)
        d.send("frame")

    def save(name):
        d.text("lib_name", name)
        click("lib_commit")
        d.wait(lambda v: "lib_insert" in v["buttons"])

    def entries():
        return sorted(json.loads(p.read_bytes())["root"]["name"] for p in
                      shelf.glob("*.json") if not p.name.endswith(".previous.json"))

    d.button("rack_enable")
    d.wait(lambda v: v["patching"])
    d.button("new_rack")
    d.text("rack_name", "Test")
    d.button("mono")
    d.apply()
    d.button("rack_back")
    d.button("definition0")
    d.button("inspect_open")
    d.button("tab_graph")
    if "modular" in d.view["buttons"]:
        d.action("modular")
    click("child_add")
    click("apply_ports")
    d.wait(lambda v: "library_save" in v["buttons"])
    before = f.session.read_bytes()
    click("library_save")
    save("Test copy")
    assert graph()["nodes"][-1]["name"] == "New rack"
    click("lib_duplicate")
    save("Another")
    click("lib_rename")
    save("Renamed")
    assert "Renamed" in entries() and "Another" not in entries()
    dest = str(f.root / "saved rack.json")
    click("lib_export")
    time.sleep(0.2)
    d.send("frame")
    d.text("lib_path", dest)
    click("lib_commit")
    assert Path(dest).is_file()
    click("lib_import")
    time.sleep(0.2)
    d.send("frame")
    d.text("lib_path", dest)
    click("lib_preview")
    save("Test copy")
    click("lib_recover")
    save("Recovered")
    assert "Recovered" in entries()
    d.text("lib_search", "blend" if len(sys.argv) == 2 else "Renamed")
    click("lib_fit")
    d.shot("library-inspection")
    assert f.session.read_bytes() == before
    click("lib_insert")
    d.wait(lambda v: len(graph()["nodes"]) == 2 and not v["pending"])
    after = f.session.read_bytes()
    name = graph()["nodes"][-1]["name"]
    assert name == ("Blend" if len(sys.argv) == 2 else "Renamed")
    if name == "Blend":
        saved = json.loads(raw)["root"]["kind"]["rack"]
        inserted = graph()["nodes"][-1]["kind"]["rack"]
        assert inserted["id"] != saved["id"]
        for side in ("inputs", "outputs"):
            assert inserted[side][0]["id"] != saved[side][0]["id"]
            assert inserted[side][0]["label"] == saved[side][0]["label"]
        assert [n["kind"] for n in inserted["nodes"]] == [{"gain": 2}, {"gain": 0.5}, "mix"]
        assert sorted(c["weight"] for c in inserted["cables"]) == [0.25, 0.75, 1, 1, 1]
    click("rack_library")
    d.wait(lambda v: "lib_search" in v["buttons"])
    d.text("lib_search", name)
    click("lib_delete")
    click("lib_cancel")
    assert name in entries()
    click("lib_delete")
    click("lib_commit")
    assert name not in entries() and f.session.read_bytes() == after
    d.close()
    f.stop()
    launch(f)
    assert graph()["nodes"][-1]["name"] == name and name not in entries()
    assert "Recovered" in entries()
    f.stop()
    print("PASS isolated rack library, file round trip, recovery, insertion and deletion")
