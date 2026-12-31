"""Matrix edits through a real attached GUI on private, safety-muted PipeWire."""

from d3b import ExitStack, setup, disk, transient, snapshot, identity, change
import json
import time

with ExitStack() as stack:
    f, d, _ = setup(stack)
    d.button("rack_activate")
    d.apply()
    initial = identity(f.settled(3))
    d.wait(lambda v: v["ports"] == 98)
    d.button("open_rack2")
    d.wait(lambda v: "cell0_0" in v["buttons"])

    def row():
        return disk(f)["racks"][2]["plan"]["outputs"][0]

    def saved(op):
        previous = disk(f)
        op()
        d.wait(
            lambda v: v["racks"]["revision"] == previous["revision"] + 1
            and not v["pending"]
        )
        d.send("frame")
        assert (
            json.loads(f.session.with_suffix(".previous.json").read_bytes()) == previous
        )
        assert row()["dry_input"] == original["dry_input"]

    original = row()
    d.button("output0")
    d.shot("output-inspector")

    def trim_positions():
        return [d.view["buttons"][k] for k in ("edit_map", "parameter0", "slider")]

    positions_before = trim_positions()
    sx, sy = positions_before[-1]
    before = snapshot(f)
    d.pointer("move", (sx, sy))
    d.pointer("down", (sx, sy))
    d.wait(transient)
    for dx in (20, 40, 60):
        old = transient(d.view)["target"]
        d.pointer("move", (sx + dx, sy))
        d.wait(lambda v: transient(v) and transient(v)["target"] > old)
        assert snapshot(f) == before and trim_positions() == positions_before
        assert "edit_map" in d.view["disabled"]
    target = transient(d.view)["target"]
    saved(lambda: d.pointer("up", (sx + 60, sy)))
    assert row()["trim_db"] == target and trim_positions() == positions_before
    saved(lambda: d.send("undo"))
    assert row() == original
    before = snapshot(f)
    d.pointer("move", (sx, sy))
    d.pointer("down", (sx, sy))
    d.wait(transient)
    d.send("escape")
    d.pointer("up", (sx, sy))
    d.wait(lambda v: not transient(v))
    assert snapshot(f) == before and trim_positions() == positions_before
    d.text("value", "-12.5")
    saved(lambda: d.send("enter"))
    assert row()["trim_db"] == -12.5
    saved(lambda: d.button("undo_send"))
    assert row() == original
    print("PASS stable Trim drag, live previews, release save, Escape, entry and undo")
    d.button("cell0_0")
    before = snapshot(f)
    d.send("text 0.5")
    d.send("escape")
    d.send("frame")
    assert d.view["workspace"] and snapshot(f) == before
    d.send("text 1.25")
    d.send("enter")
    d.send("frame")
    assert "inline_send" in d.view["buttons"] and snapshot(f) == before
    d.send("escape")
    d.send("frame")
    for ch in "0.25":
        d.send("text " + ch)
    saved(lambda: d.send("enter"))
    assert row()["sends"][-1]["coefficient"] == 0.25, row()
    print("PASS inline entry and Escape")
    before = snapshot(f)
    cell = d.view["buttons"]["cell0_0"]
    d.button("mix_display")
    d.shot("matrix-db")
    d.button("mix_help")
    d.send("frame")
    assert d.view["buttons"]["cell0_0"] == cell
    d.button("mix_help")
    d.button("mix_display")
    assert snapshot(f) == before
    d.button("output0")
    d.shot("multiple-sends")
    d.button("cell0_0")
    d.text("send_value", "-0.5")
    saved(lambda: d.send("enter"))
    assert row()["sends"][-1]["coefficient"] == -0.5
    saved(lambda: d.button("send_unity"))
    assert row()["sends"][-1]["coefficient"] == 1
    saved(lambda: d.send("delete"))
    assert row() == original
    saved(lambda: d.send("undo"))
    assert row()["sends"][-1]["coefficient"] == 1
    print("PASS polarity, unity, Delete and undo")

    def positions():
        return [d.view["buttons"][k] for k in ("edit_map", "mix_diagnostics")]

    baseline = positions()
    x, y = d.view["buttons"]["cell0_0"]
    before = snapshot(f)
    d.pointer("down", (x, y))
    for n in (12, 20, 40):
        d.pointer("move", (x - n, y))
        d.wait(
            lambda v: transient(v)
            and abs(transient(v)["target"] - (1 - n * 0.005)) < 1e-4
        )
        assert snapshot(f) == before
        assert positions() == baseline and "edit_map" in d.view["disabled"]
    saved(lambda: d.pointer("up", (x - 40, y)))
    assert positions() == baseline and "edit_map" not in d.view["disabled"]
    assert abs(row()["sends"][-1]["coefficient"] - 0.8) < 1e-4
    before = snapshot(f)
    d.pointer("down", (x, y))
    d.pointer("move", (x - 20, y))
    d.wait(transient)
    d.send("escape")
    d.pointer("up", (x - 20, y))
    assert positions() == baseline
    d.wait(lambda v: not transient(v))
    assert snapshot(f) == before
    assert positions() == baseline and "edit_map" not in d.view["disabled"]
    print(
        "PASS continued previews, one release save, cancelled drag and stable routing controls"
    )
    sx, sy = d.view["buttons"]["send_slider"]
    d.pointer("move", (sx, sy))
    d.pointer("down", (sx, sy))
    d.wait(transient)
    d.pointer("move", (sx - 50, sy))
    d.wait(lambda v: transient(v) and transient(v)["target"] < 0)
    assert snapshot(f) == before
    assert positions() == baseline and "edit_map" in d.view["disabled"]
    saved(lambda: d.pointer("up", (sx - 50, sy)))
    assert row()["sends"][-1]["coefficient"] < 0
    d.button("mix_diagnostics")
    time.sleep(0.3)
    d.shot("matrix")
    d.button("mix_diagnostics")
    saved(lambda: d.button("send_remove"))
    assert row() == original
    time.sleep(0.55)  # Separate the prior Remove click from the double-click.
    d.click((x, y))
    saved(lambda: d.click((x, y)))
    assert row()["sends"][-1]["coefficient"] == 1
    saved(lambda: d.button("undo_send"))
    assert row() == original
    print("PASS slider, double-click unity and undo creation")
    # No review checkbox for an advanced edit with an unchanged bypass.
    d.button("edit_map")
    time.sleep(0.28)
    d.button("add_send0")
    d.send("frame")
    assert "save_map" in d.view["buttons"] and "review_map" not in d.view["buttons"]
    assert "map_checked" not in d.view["buttons"]
    d.button("cancel_map")
    time.sleep(0.28)
    assert row() == original
    d.button("cell0_0")
    d.send("text 0.3")
    d.send("frame")
    assert "inline_send" in d.view["buttons"]
    rev = disk(f)["revision"]
    f.edit("rack-commit", change(-7))
    d.wait(lambda v: v["racks"]["revision"] == rev + 1)
    d.send("enter")
    d.send("frame")
    assert "inline_send" not in d.view["buttons"]
    assert row()["trim_db"] == -7 and row()["sends"] == original["sends"]
    print("PASS advanced mix without bypass change and stale draft rejection")
    assert identity(f.wait()) == initial
    d.close()
    f.stop()

with ExitStack() as stack:
    f, d, _ = setup(stack)
    f.edit("activate")
    initial = identity(f.settled(3))
    d.wait(lambda v: v["ports"] == 98)
    d.button("open_rack1")
    d.wait(lambda v: "link_pair" in v["buttons"])

    def levels():
        return [o["trim_db"] for o in disk(f)["racks"][1]["plan"]["outputs"]]

    def stereo_save(op):
        rev = disk(f)["revision"]
        op()
        d.wait(lambda v: v["racks"]["revision"] == rev + 1 and not v["pending"])
        d.send("frame")

    d.text("value", "-9")
    stereo_save(lambda: d.send("enter"))
    assert levels() == [-9, -6]
    d.button("link_pair")
    d.send("frame")
    x, y = d.view["buttons"]["slider"]
    d.pointer("move", (x, y))
    d.pointer("down", (x, y))
    d.wait(lambda v: v["racks"]["workers"][1]["transient"])
    assert d.view["racks"]["workers"][1]["transient"]["peer"]
    assert d.view["buttons"]["slider"] == [x, y] and levels() == [-9, -6]
    stereo_save(lambda: d.pointer("up", (x, y)))
    left, right = levels()
    assert left == right and left < -9
    stereo_save(lambda: d.send("undo"))
    assert levels() == [-9, -6]
    assert identity(f.wait()) == initial
    print("PASS linked preview and single-revision undo to unequal trims")
    d.close()
    f.stop()
