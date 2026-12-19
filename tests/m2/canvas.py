"""Drive real egui input on disposable Wayland and PipeWire servers only."""

from contextlib import ExitStack
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "m1"))
from patch import Panel, f, it

it.OUT = Path("target/m2-a")
it.OUT.mkdir(exist_ok=True)


def check(stack):
    screen = f.display(stack)
    _, cmd, run, start, dump, root, env, _ = f.server(stack)
    rows = f.verify(run, dump, 0)
    ids = {r["name"]: r["id"] for r in rows if r["type"] == "Node"}
    external = {r["id"] for r in rows if r["type"] == "Link"}

    def defaults():
        return [o for o in dump() if f.m0["kind"](o) == "Metadata"], {
            p.name: p.read_bytes() for p in root.glob("*.conf")
        }

    before = defaults()
    cmd("a")
    d = Panel(start, screen, env, root / f.REMOTE)
    bg = (18, 95)

    def menu(name, shot=None):
        d.pointer("right", bg)
        d.pointer("release", bg)
        d.send("frame")
        if shot:
            d.capture(shot)
        d.button(name)
        d.send("frame")

    def box(a=bg, b=(1890, 965), mod="down", shot=None):
        d.pointer(mod, a)
        d.pointer("move", b)
        if shot:
            d.capture(shot)
        d.pointer("up", b)

    def selection():
        return set(d.view["selected"]), set(d.view["selected_links"])

    def refused():
        n = d.view["submitted"]
        d.send("delete")
        assert d.view["submitted"] == n and not d.view["modal"], d.view

    box((650, 140), (875, 535), shot="marquee")
    assert not selection()[0] and selection()[1] and selection()[1] <= external
    box()
    all_items = selection()
    assert all_items == (set(ids.values()), external), all_items
    refused()
    menu("nodes", "selection")
    assert selection() == (all_items[0], set())
    box(mod="add")
    assert selection() == all_items
    menu("links")
    assert selection() == (set(), external)
    refused()
    menu("clear")
    assert selection() == (set(), set())

    def matrix(w, h):
        x, y = w - 30, h - 115
        for a, b in [
            (bg, (x, y)),
            ((x, y), bg),
            ((18, y), (x, 95)),
            ((x, 95), (18, y)),
        ]:
            box(a, b)
            assert selection() == all_items, selection()
            box(a, b, "ctrl")
            assert selection() == (set(), set())
            box(a, b, "add")
            assert selection() == all_items
            box(a, b, "subtract")
            assert selection() == (set(), set())
        print("four directions and four modifier states passed", d.view["camera"][0])

    matrix(1920, 1080)
    # A single visible external wire is inspectable. Its selection survives pan.
    app = ids["app5"]
    a, b = d.point(app, 362, 62), d.point(ids["slack_sink"], 0, 62)
    d.click(tuple((x + y) / 2 for x, y in zip(a, b)))
    d.send("frame")
    assert d.view["wire"] in external and "remove" not in d.view["buttons"]
    current = selection()
    d.pointer("pan", a)
    d.pointer("move", (a[0] + 30, a[1] + 10))
    d.send("escape")
    d.pointer("end", a)
    assert selection() == current
    d.send("escape")
    d.send("frame")
    d.send("fit")
    for n in ["app0", "games_sink", "recorder_sink"]:
        pt = d.point(ids[n])
        d.pointer("add", pt)
        d.pointer("unadd", pt)
    assert len(selection()[0]) == 3
    initial = d.view["positions"]
    menu("Top", "align")
    moved = d.view["positions"]
    assert moved != initial and len({moved[str(k)][1] for k in selection()[0]}) == 1
    d.send("undo")
    assert d.view["positions"] == initial
    d.send("redo")
    assert d.view["positions"] == moved
    d.send("undo")
    menu("clear")
    for size in [(2560, 1440), (3840, 2160)]:
        d.resize(*size)
        d.send("fit")
        box(bg, (size[0] - 10, size[1] - 102), shot=f"box-{size[0]}")
        assert selection() == all_items
        menu("clear")
        matrix(*size)
    d.resize(1920, 1080)
    d.send("fit")
    assert not d.view["submitted"]
    assert not [e for e in cmd("a") if e[2] != "Client"]
    d.enable()
    src, dst = ids["games_sink"], ids["recorder_sink"]
    for n, y in [(src, 62), (src, 86), (ids["app0"], 62)]:
        d.finish(d.drag(d.point(n, 362, y), d.point(dst, 0, y)))
    owned = set(d.view["owned"])
    assert len(owned) == 3
    active = f.verify(run, dump, None)
    assert all(r in active for r in rows if r["type"] == "Link")
    assert {r["id"] for r in active if r["type"] == "Link"} == external | owned
    box()
    refused()
    menu("links")
    assert selection() == (set(), owned | external)
    refused()
    menu("removable", "filter")
    assert selection() == (set(), owned)
    d.send("find")
    d.send("hold_delete")
    assert not d.view["modal"]
    d.send("escape")
    d.send("delete")  # held key, then release
    assert not d.view["modal"]
    d.send("delete")
    assert d.view["modal"], d.view
    d.send("frame")
    d.capture("review")
    d.button("cancel")
    assert d.view["submitted"] == 3 and selection() == (set(), owned)
    d.send("delete")
    cmd("+")
    deadline = time.monotonic() + 2
    while d.view["modal"] and time.monotonic() < deadline:
        d.send("frame")
    assert not d.view["modal"] and d.view["submitted"] == 3
    cmd("-")
    deadline = time.monotonic() + 2
    while len(d.view["positions"]) != 22 and time.monotonic() < deadline:
        d.send("frame")
    assert selection() == (set(), owned)
    assert [(op, t) for op, _, t in cmd("a") if t != "Client"] == [
        ("+", "Link")
    ] * 3 + [("+", "Node")] + [("+", "Port")] * 4 + [("-", "Port")] * 4 + [
        ("-", "Node")
    ]
    menu("disconnect")
    assert d.view["modal"]
    d.button("confirm")
    d.send("frame")
    assert d.view["submitted"] == 4, d.view
    elapsed = d.finish(time.monotonic())
    assert (
        not d.view["owned"]
        and len(d.view["result"]) == 3
        and all("Removed" in l for l in d.view["result"])
    ), d.view
    print("batch results", d.view["result"], "post-submit wait ms", elapsed)
    # Final link removal can precede a node's switch to idle. Let that
    # observation settle before pressing, or the stale-drag guard cancels
    # this independent gesture. Never accept the previous operation's result.
    time.sleep(0.15)
    d.send("frame")
    start_time = d.drag(d.point(src, 362, 62), d.point(dst, 0, 62))
    assert d.view["submitted"] == 5, d.view
    d.finish(start_time)
    assert len(d.view["owned"]) == 1
    box()
    menu("removable")
    d.send("delete")
    assert not d.view["modal"] and d.view["submitted"] == 6, d.view
    d.finish(time.monotonic())
    d.close()
    after = f.verify(run, dump, 0)
    # The private server leaves a previously suspended sink idle after use.
    expected = [
        dict(r, state="idle") if r["id"] == dst and r["type"] == "Node" else r
        for r in rows
    ]
    assert after in (rows, expected) and defaults() == before
    print("recorder idle after use", after != rows)
    changes = [(op, t) for op, _, t in cmd("a") if t != "Client"]
    assert changes == [(op, "Link") for op in "---+-"], changes
    print("PASS", changes)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions required")
    with ExitStack() as stack:
        check(stack)
