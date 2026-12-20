"""Verify diagnostic identity and navigation, with zero links or audio."""

from live import Live, ExitStack, worker, out
from d2 import Editor, it, qa
from d3a import resize
from lab import by

with ExitStack() as stack:
    f = Live(stack, 256, True)
    del f.env["SHOAL_D5_PRIVATE"]
    before = worker(f.status, f.id)
    document = f.session.read_bytes()
    it.CLI = (out / "gui").resolve()
    it.OUT = out
    rows = f.dump()
    assert not by(rows, "Link")
    d = Editor(
        lambda *args: f.start(*args, "--session", "studio", "--attach"),
        qa.display(stack),
        f.env,
        f.socket,
        expected=[len(by(rows, "Node")), len(by(rows, "Port")), 0],
    )
    d.wait(lambda v: v.get("racks"))
    resize(d, 1920, 1080)
    if "open_rack0" not in d.view["buttons"]:
        d.button("racks")
    d.button("open_rack0")
    d.button("tab_processors")
    d.shot("idle")
    assert not d.view.get("plugin_feedback")
    d.button("back_graph")
    resize(d, 3840, 2160)
    d.send("scale125")
    d.wait(lambda v: v["scale"] == 1.25)
    if "open_rack0" not in d.view["buttons"]:
        d.button("racks")
    d.button("open_rack0")
    d.shot("idle4k")
    d.close()
    after = worker(f.wait(), f.id)
    assert after["pid"] == before["pid"] and after["generation"] == before["generation"]
    assert after["native"]["samples"] == 0 and not after["links"]
    assert f.session.read_bytes() == document
    f.stop()
    print("PASS idle navigation, zero native samples or edits")
