"""Matrix transactions through the attached GUI on private PipeWire and Sway."""
from d3b import ExitStack, setup, disk, identity, change
import json
import time

with ExitStack() as stack:
    f, d, _ = setup(stack)
    f.edit("activate")
    initial = identity(f.settled(3))
    d.wait(lambda v: v["ports"] == 98)
    d.button("open_rack2")
    d.wait(lambda v: "matrix_presets" in v["buttons"])

    def click(key):
        d.button(key)
        time.sleep(0.2)
        d.send("frame")

    def select(key):
        click("matrix_selector")
        click(key)

    def save(op):
        before = disk(f)
        op()
        d.wait(lambda v: v["racks"]["revision"] == before["revision"] + 1 and not v["pending"])
        d.send("frame")
        assert json.loads(f.session.with_suffix(".previous.json").read_bytes()) == before
        assert initial == identity(f.wait())

    def racks():
        return disk(f)["racks"]

    original = racks()
    click("matrix_presets")
    select("stereo5")
    d.shot("matrix-preset")
    assert racks() == original
    save(lambda: click("matrix_apply"))
    mixed = racks()
    assert mixed[:2] == original[:2]
    a, b = mixed[2]["plan"]["outputs"]
    assert [s["coefficient"] for s in a["sends"]] == [1, 0.5, -0.5]
    assert [s["coefficient"] for s in b["sends"]] == [0.5, -0.5]
    click("matrix_presets")
    d.text("matrix_name", "My mix")
    click("matrix_save")
    d.text("matrix_name", "Side")
    click("matrix_rename")
    click("matrix_cancel")
    path = f.root / "data/shoal/matrix-presets.json"
    assert json.loads(path.read_bytes())[0]["name"] == "Side"
    save(lambda: d.send("undo"))
    assert racks() == original
    click("matrix_presets")
    select("user_matrix0")
    d.shot("matrix-recall")
    save(lambda: click("matrix_apply"))
    assert racks() == mixed
    click("matrix_presets")
    select("user_matrix0")
    click("matrix_delete")
    click("matrix_delete")
    assert json.loads(path.read_bytes()) == []
    d.send("escape")
    d.send("frame")
    assert "matrix_apply" not in d.view["buttons"] and racks() == mixed
    save(lambda: click("undo_send"))
    assert racks() == original
    for key in ("matrix_clear", "matrix_identity"):
        click("matrix_presets")
        select(key)
        save(lambda: click("matrix_apply"))
        plan = racks()[2]["plan"]
        for i, out in enumerate(plan["outputs"]):
            expected = [] if key == "matrix_clear" else [
                dict(source=plan["inputs"][i]["port"]["id"], coefficient=1)
            ]
            assert out["sends"] == expected
        save(lambda: d.send("undo"))
        assert racks() == original
    click("matrix_presets")
    rev = disk(f)["revision"]
    f.edit("rack-commit", change(-7))
    d.wait(lambda v: v["racks"]["revision"] == rev + 1)
    assert "matrix_apply" in d.view["disabled"]
    click("matrix_cancel")
    assert racks()[2]["plan"]["outputs"][0]["trim_db"] == -7
    d.close()
    f.stop()
    print("PASS preview, region, library CRUD, atomic undo and stable workers")
