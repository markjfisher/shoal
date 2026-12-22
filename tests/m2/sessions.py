"""Exercise Slice B with three private daemon lifetimes and disposable XDG homes."""

from contextlib import ExitStack
import json
import math
from pathlib import Path
import sys
import time
import subprocess as sp

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "m1"))
from patch import Panel, f, it

it.OUT = Path("target/m2-b")
it.OUT.mkdir(exist_ok=True)
CLI = f.m0["CLI"]
SOURCE = Path("tests/m2/sessions/v1.json").absolute()


def camera(d):
    s, x, y = d.view["camera"]
    w, h = d.view["size"]
    return ((34 + w / 2 - x) / s, (116 + h / 2 - y) / s, s)


def equal(actual, expected):
    delta = math.dist(actual[:2], expected[:2]) * actual[2]
    zoom = abs(actual[2] / expected[2] - 1)
    print("camera error pt, relative scale", delta, zoom)
    assert delta <= 1 and zoom <= 0.001, (actual, expected)


def check(stack):
    screen = f.display(stack)
    server, cmd, run, start, dump, root, env, diag = f.server(stack)
    data = root / "data"
    state = root / "state"
    env.update(XDG_DATA_HOME=str(data), XDG_STATE_HOME=str(state))
    sessions = data / "shoal/sessions"
    path = sessions / "studio.json"
    socket = root / f.REMOTE
    before = f.verify(run, dump, 0)
    cmd("a")

    def audit():
        changes = [e for e in cmd("a") if e[2] != "Client"]
        assert not changes, changes

    def files():
        return [
            (p, p.stat().st_mtime_ns, p.read_bytes())
            for directory in [data, state]
            for p in directory.rglob("*")
            if p.is_file()
        ]

    def launch(named=True):
        def spawn(*args):
            return start(*args, *(["--session", "studio"] if named else []))

        return Panel(spawn, screen, env, socket)

    def nodes(rows):
        return {r["name"]: r["id"] for r in rows if r["type"] == "Node"}

    ids = nodes(before)
    run(CLI, "--validate", SOURCE)
    initial = files()

    # The integrated GUI includes the C diagnostic CLI. An unresolved
    # enabled endpoint is exit 1 even when preview itself succeeded.
    def preview():
        result = sp.run(
            [CLI, "--remote", socket, "--dry-run", SOURCE],
            env=env,
            text=True,
            capture_output=True,
            timeout=5,
        )
        diag(CLI, result.stderr)
        assert result.returncode == 1
        return result.stdout

    plans = [preview() for _ in range(2)]
    print(plans[0])
    assert plans[0] == plans[1] and all(
        t in plans[0]
        for t in [
            "4/5 matched",
            "Satisfied · external",
            "Would create",
            "Paused",
            "Waiting",
            "0 releases",
        ]
    )
    assert files() == initial
    audit()
    run(CLI, "--import", SOURCE, "studio")
    session = json.loads(path.read_text())
    assert session["uuid"] != json.loads(SOURCE.read_text())["uuid"]
    d = launch(False)
    d.button("sessions")
    d.button("open")
    d.button("open_studio")
    d.send("frame")
    d.capture("preview")
    assert not state.exists()
    d.button("open_layout")
    d.send("frame")
    assert d.view["positions"][str(ids["app0"])] == [-42.0, 252.0]
    d.button("views")
    d.button("recall0")
    d.send("frame")
    equal(camera(d), (790, 300, 1.15))
    d.capture("recall")
    d.button("session_close")
    # Explicit group move and two more bookmarks.
    for name in ["games_sink", "recorder_sink"]:
        pt = d.point(ids[name])
        d.pointer("add", pt)
        d.pointer("unadd", pt)
    assert len(d.view["selected"]) == 2, d.view["selected"]
    pt = d.point(ids["games_sink"])
    d.pointer("down", pt)
    end = pt[0] + 45, pt[1] + 8
    d.pointer("move", end)
    d.pointer("up", end)
    moved = d.view["positions"]
    assert moved[str(ids["games_sink"])] != [790.0, 252.0]
    for i, label in enumerate(["Mix", "Overview"]):
        d.send("fit" if i else "actual")
        d.button("views")
        d.button("bookmark_name")
        d.send("text " + label)
        d.button("bookmark")
        if i == 0:
            d.button("session_close")
    d.capture("bookmarks")
    assert json.loads(path.read_text()) == session
    d.button("save_layout")
    d.button("session_close")
    saved = json.loads(path.read_text())
    assert saved["routes"] == session["routes"] and saved["revision"] == 1
    assert len(saved["bookmarks"]) == 3 and len(saved["nodes"]) == 22, saved
    assert json.loads((sessions / "studio.previous.json").read_text()) == session
    d.pointer("pan", (450, 345))
    d.pointer("end", (550, 415))
    last = camera(d)
    time.sleep(0.7)
    d.send("frame")
    assert (state / "shoal" / (saved["uuid"] + ".json")).exists()
    assert not d.view["submitted"]
    d.close()
    audit()
    assert f.verify(run, dump, 0) == before
    # Restart with reversed creation order. Reuse the same isolated socket.
    server.terminate()
    server.wait(3)
    env["SHOAL_REVERSE"] = "1"
    server, cmd, run, start, dump, _, env, diag = f.m0["provision"](
        root, env, start, run, diag
    )
    for pair in f.m0["PAIRS"]:
        run("pw-link", "-r", f.REMOTE, *pair)
    after = f.verify(run, dump, 0)
    new = nodes(after)
    assert ids["games_sink"] != new["games_sink"] and ids["app0"] != new["app0"]
    cmd("a")
    d = launch()
    equal(camera(d), last)
    for name in ids:
        if name != "midi-dump":
            assert d.view["positions"][str(new[name])] == moved[str(ids[name])], name
    print(
        "changed IDs",
        sum(ids[k] != new[k] for k in ids),
        "position matches",
        len(ids) - 1,
    )
    d.resize(2560, 1440)
    equal(camera(d), last)
    d.button("views")
    for i, b in enumerate(saved["bookmarks"]):
        d.button("recall" + str(i))
        d.send("frame")
        equal(camera(d), (*b["view"]["center"], b["view"]["zoom"]))
    d.capture("restored")
    d.send("escape")
    for scale in (2, 1):
        sp.run(
            ["swaymsg", f"output HEADLESS-1 scale {scale}"],
            env=screen,
            check=True,
            stdout=sp.DEVNULL,
        )
        time.sleep(0.4)
        d.send("frame")
        print("output scale", scale, d.view["size"])
        assert d.view["size"][0] == 2560 / scale - 68
        equal(camera(d), (*b["view"]["center"], b["view"]["zoom"]))
    audit()
    cmd("+")
    late = nodes(f.verify(run, dump, 1))["temporary"]
    time.sleep(0.2)
    d.send("frame")
    assert d.view["positions"][str(late)] == [-620.0, 560.0]
    cmd("-")
    time.sleep(0.2)
    d.send("frame")
    assert str(late) not in d.view["positions"]
    assert not d.view["submitted"] and json.loads(path.read_text()) == saved
    assert [(op, k) for op, _, k in cmd("a") if k != "Client"] == [("+", "Node")] + [
        ("+", "Port")
    ] * 4 + [("-", "Port")] * 4 + [("-", "Node")]
    # Restart again with the same GUI and verify the M1 explicit retry path.
    assert f.verify(run, dump, 0) == after
    current = camera(d)
    server.terminate()
    server.wait(3)
    deadline = time.monotonic() + 3
    while "Disconnected" not in d.view["phase"] and time.monotonic() < deadline:
        d.send("frame")
    assert "Disconnected" in d.view["phase"]
    env.pop("SHOAL_REVERSE")
    server, cmd, run, start, dump, _, env, diag = f.m0["provision"](
        root, env, start, run, diag
    )
    for pair in f.m0["PAIRS"]:
        run("pw-link", "-r", f.REMOTE, *pair)
    after = f.verify(run, dump, 0)
    cmd("a")
    d.send("retry")
    d.send("frame")
    final = nodes(after)
    assert (
        d.view["generation"] == 2
        and d.view["phase"] == "Live"
        and not d.view["patching"]
    )
    equal(camera(d), current)
    for name in ids:
        if name != "midi-dump":
            assert d.view["positions"][str(final[name])] == moved[str(ids[name])]
    assert not d.view["submitted"]
    print(
        "PASS same-window PipeWire restart, 21 positions, generation",
        d.view["generation"],
    )
    d.close()
    assert f.verify(run, dump, 0) == after
    run(CLI, "--export", "studio", root / "copy.json")
    assert json.loads((root / "copy.json").read_text()) == saved
    audit()
    # Import into a fresh data root, without camera history.
    env["XDG_DATA_HOME"] = str(root / "other")
    run(CLI, "--import", root / "copy.json", "other")
    copy = json.loads((root / "other/shoal/sessions/other.json").read_text())
    assert copy["uuid"] != saved["uuid"] and copy["revision"] == 0
    assert dict(copy, uuid=saved["uuid"], revision=saved["revision"]) == saved
    env["XDG_DATA_HOME"] = str(data)

    def close_request():
        sp.run(["swaymsg", "kill"], env=screen, check=True, stdout=sp.DEVNULL)
        time.sleep(0.16)
        d.send("frame")

    # A bad local camera cannot invalidate a good portable document.
    camera_path = state / "shoal" / (saved["uuid"] + ".json")
    camera_path.write_text('{"center":[0,0],"zoom":-1}')
    d = launch()
    fitted = camera(d)
    d.send("fit")
    equal(camera(d), fitted)
    d.send("reset")
    close_request()
    d.capture("close")
    d.button("session_close")
    assert d.proc.poll() is None and not d.view["session"]["visible"], d.view["session"]
    close_request()
    d.button("discard_exit")
    assert not d.view["session"]["visible"], d.view["session"]
    assert d.proc.wait(3) == 0
    assert json.loads(path.read_text()) == saved
    d = launch(False)
    d.send("new")
    d.button("session_name")
    d.send("text new-layout")
    d.button("create")
    d.send("frame")
    close_request()
    d.button("save_exit")
    assert not d.view["session"]["visible"], d.view["session"]
    assert d.proc.wait(3) == 0
    created = json.loads((sessions / "new-layout.json").read_text())
    assert (
        created["revision"] == 1
        and len(created["nodes"]) == 21
        and created["routes"] == []
    )
    audit()
    print(
        "PASS import into empty storage, invalid camera, close cancel/discard/save, new layout"
    )
    print(
        "PASS persistent positions, late arrival, bookmarks, camera and unchanged routing"
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions required")
    with ExitStack() as stack:
        check(stack)
