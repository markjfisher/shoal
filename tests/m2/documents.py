"""Drive session workflows via real egui input on a disposable graph and Wayland display."""

from contextlib import ExitStack
import json
from pathlib import Path
import time

from sessions import Panel, SOURCE, f, it


def check(stack):
    screen = f.display(stack)
    _, cmd, run, start, dump, root, env, _ = f.server(stack)
    baseline = f.verify(run, dump, 0)
    ids = {r["name"]: r["id"] for r in baseline if r["type"] == "Node"}
    cmd("a")
    data = root / "data"
    home = root / "home"
    home.mkdir()
    env.update(
        HOME=str(home), XDG_DATA_HOME=str(data), XDG_STATE_HOME=str(root / "state")
    )
    sessions = data / "shoal/sessions"
    folder = home / "files"
    folder.mkdir()
    source = folder / "mix desk.json"
    source.write_bytes(SOURCE.read_bytes())
    # Stand in only for the native picker process on disposable Wayland.
    # Exercise its argv contract, cancellation, polling and spaces in stdout.
    picker = home / "zenity"
    picker.write_text(r"""#!/bin/sh
case "$*" in
    *--file-selection*--file-filter=*"*.json"*) ;;
    *) exit 2 ;;
esac
case "$*" in *--save*) test -e "$HOME/save" || exit 2 ;; esac
test -e "$HOME/cancel" && exit 1
printf '%s\n' "$HOME/files/mix desk.json"
""")
    picker.chmod(0o700)
    env["PATH"] = f"{home}:/usr/bin"
    d = Panel(start, screen, env, root / f.REMOTE)

    def wait_for_picker():
        limit = time.monotonic() + 4
        while True:
            d.send("frame")
            if "browse" in d.view["buttons"]:
                break
            assert time.monotonic() < limit

    def state(dirty=False, name="studio", visible=False):
        d.send("frame")
        doc = d.view["session"]
        assert (doc["name"], doc["dirty"], doc["visible"]) == (
            name,
            dirty,
            visible,
        ), doc

    def fill(key, value):
        d.button(key)
        d.send("all")
        d.send("text " + str(value))
        d.send("frame")

    def move():
        pt = d.point(ids["games_sink"])
        d.pointer("down", pt)
        end = (pt[0] - 35, pt[1] + 10)
        d.pointer("move", end)
        d.pointer("up", end)

    def snapshot():
        return [
            (p, p.stat().st_ino, p.stat().st_mtime_ns, p.read_bytes())
            for p in sorted(sessions.glob("*.json"))
        ]

    d.send("import")
    wait_for_picker()
    fill("path", folder)
    anchor = d.view["buttons"]["session_close"]
    (home / "cancel").touch()
    d.button("browse")
    wait_for_picker()
    assert d.view["session"]["file"] == str(folder)
    (home / "cancel").unlink()
    d.button("browse")
    wait_for_picker()
    state(name=None, visible=True)
    assert d.view["buttons"]["session_close"] == anchor
    assert d.view["session"]["candidate"] == "mix_desk", d.view["session"]
    d.capture("import")
    d.send("escape")
    state(name=None)
    assert not sessions.exists()
    d.send("import")
    wait_for_picker()
    bad = home / "invalid.json"
    bad.write_text('{"schema":999}')
    fill("path", bad)
    d.button("preview_file")
    assert "import_open" not in d.view["buttons"]
    fill("path", source)
    d.send("enter")
    fill("session_name", "invalid/name")
    assert "import_open" in d.view["disabled"], d.view["session"]
    fill("session_name", "studio")
    d.button("import_open")
    state()
    path = sessions / "studio.json"
    original = json.loads(path.read_text())
    assert original["uuid"] != json.loads(source.read_text())["uuid"]
    assert original["revision"] == 0 and d.view["links"] == 16
    initial = snapshot()
    d.button("sessions")
    state(visible=True)
    assert {"save_layout", "discard"} <= set(d.view["disabled"])
    d.capture("saved")
    d.button("session_close")
    move()
    state(True)
    d.send("undo")
    state()
    d.send("save")
    assert snapshot() == initial
    d.send("redo")
    state(True)
    (home / "save").touch()
    d.send("export")
    wait_for_picker()
    fill("path", folder)
    d.button("browse")
    wait_for_picker()
    d.send("frame")
    assert "export_saved" in d.view["disabled"]
    d.send("escape")
    state(True)
    assert source.read_bytes() == SOURCE.read_bytes()
    d.send("export")
    wait_for_picker()
    output = home / "saved.json"
    fill("path", output)
    assert d.view["buttons"]["session_close"] == anchor
    d.capture("export")
    d.send("enter")
    state(True, visible=True)
    assert json.loads(output.read_text()) == original
    d.button("session_close")
    d.send("save")
    state()
    saved = json.loads(path.read_text())
    assert saved["revision"] == 1 and saved["routes"] == original["routes"]
    files = snapshot()
    d.send("save")
    assert files == snapshot()
    print(
        "PASS import preview, suggested name, validation, cancellation, export protection, saved copy, undo and unchanged saves"
    )
    d.button("views")
    fill("bookmark_name", "Close up")
    d.button("bookmark")
    state(True, visible=True)
    fill("bookmark_name", "New view")
    d.button("rename1")
    d.button("delete_view1")
    state(visible=True)
    old = d.view["camera"]
    d.pointer("pan", (930, 600))
    d.pointer("end", (955, 640))
    assert old != d.view["camera"]
    d.button("session_close")
    state()
    cmd("+")
    time.sleep(0.2)
    state()
    cmd("-")
    time.sleep(0.2)
    state()
    assert [k for _, _, k in cmd("a") if k != "Client"] == ["Node"] + ["Port"] * 8 + [
        "Node"
    ]
    d.send("actual")
    d.enable()
    before = d.view["positions"]
    src, dst = ids["games_sink"], ids["recorder_sink"]
    d.finish(d.drag(d.point(src, 362, 62), d.point(dst, 0, 62), "drag"))
    state()
    assert len(d.view["owned"]) == 1 and d.view["links"] == 17
    owned = d.view["owned"]
    move()
    state(True)
    d.button("views")
    d.button("delete_view0")
    d.button("sessions")
    d.capture("dirty")
    d.button("discard")
    state(visible=True)
    assert (
        before == d.view["positions"]
        and owned == d.view["owned"]
        and d.view["patching"]
    )
    d.button("views")
    d.send("frame")
    assert "recall0" in d.view["buttons"]
    d.button("session_close")
    assert files == snapshot()
    assert [(op, k) for op, _, k in cmd("a") if k != "Client"] == [("+", "Link")]
    assert len([r for r in f.verify(run, dump, None) if r["type"] == "Link"]) == 17
    print(
        "PASS camera, topology churn, bookmark reversal, temporary routing and discard with live link"
    )
    d.send("new")
    fill("session_name", "other")
    d.button("create")
    state(True, "other")
    d.send("save")
    state(False, "other")
    d.send("open")
    d.button("open_studio")
    d.send("frame")
    d.capture("switch")
    d.button("open_layout")
    state()
    d.button("sessions")
    d.button("recovery")
    d.button("open_studio")
    d.send("frame")
    d.capture("recovery")
    d.button("recover_open")
    state(False, "studio-recovered")
    assert (
        json.loads((sessions / "studio-recovered.json").read_text())["nodes"]
        == original["nodes"]
    )
    assert owned == d.view["owned"] and d.view["submitted"] == 1
    assert not [k for _, _, k in cmd("a") if k != "Client"]
    d.button("sessions")
    d.button("save_as")
    fill("session_name", "independent")
    d.button("save_copy")
    state(False, "independent")
    copy = json.loads((sessions / "independent.json").read_text())
    recovered = json.loads((sessions / "studio-recovered.json").read_text())
    assert copy["uuid"] != recovered["uuid"] and copy["revision"] == 0
    assert (
        dict(copy, uuid=recovered["uuid"], revision=recovered["revision"]) == recovered
    )
    d.close()
    time.sleep(0.25)
    assert len([r for r in f.verify(run, dump, None) if r["type"] == "Link"]) == 16
    print("PASS session switching and recovery with temporary ownership preserved")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions required")
    it.OUT = Path("target/refine")
    it.OUT.mkdir(exist_ok=True)
    with ExitStack() as stack:
        check(stack)
