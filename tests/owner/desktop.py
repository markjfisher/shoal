"""Owner routing rehearsal. All graph operations use the verified M0 replica."""

from check import Preview, ExitStack, by, out
from operations import ready
import json, sys, time


def moves(f, mode):
    base = f.wait()
    links = f.links()
    applied = [(w["pid"], w["applied_sequence"]) for w in base["muted_workers"]]

    def check(n):
        s = f.wait(lambda s: len(s["links"]) == len(links) + n)
        assert s["owner_preview"]["armed"] and not s["fault"]
        assert all(r["state"] == "satisfied" for r in s["routes"])
        assert all(w["render_permitted"] for w in s["muted_workers"])
        assert applied == [
            (w["pid"], w["applied_sequence"]) for w in s["muted_workers"]
        ]
        assert links.items() <= f.links().items()

    taps = [
        ("capture:capture_AUX0", "null_sink:playback_FL"),
        ("mic_sink:capture_FL", "null_sink:playback_FR"),
        ("app4:monitor_FL", "mic_sink:input_FL"),
    ]
    if mode == "move":
        taps = []
    for i, edge in enumerate(taps):
        f.link(*edge)
        check(i + 1)
    for bus in ([] if mode == "taps" else ["null", "chrome"]):
        for ch in ["FL", "FR"]:
            f.link("app5:monitor_" + ch, bus + "_sink:playback_" + ch)
        check(len(taps) + 2)
        for ch in ["FL", "FR"]:
            f.link("-d", "app5:monitor_" + ch, bus + "_sink:playback_" + ch)
        check(len(taps))
    for i, edge in enumerate(reversed(taps)):
        f.link("-d", *edge)
        check(2 - i)
    print(mode, "· original links, workers and applied controls unchanged")


def incident(f, legacy):
    f.launch()
    f.stage()
    base = ready(f)
    print("armed", len(base["links"]))
    old = f.links()
    for edge in [
        ("app4:monitor_FL", "chrome_sink:playback_FL"),
        ("capture:capture_AUX0", "null_sink:playback_FL"),
    ]:
        f.link(*edge)
        time.sleep(0.3)
        s = f.call("status", allow=(0, 1, 4))
        print(edge, s["owner_preview"]["armed"], s["fault"], len(s["links"]))
        if legacy and edge[0].startswith("capture"):
            assert s["fault"] and not s["owner_preview"]["armed"]
        else:
            assert s["owner_preview"]["armed"] and not s["fault"]
            assert all(r["state"] == "satisfied" for r in s["routes"])
            assert all(w["render_permitted"] for w in s["muted_workers"])
            assert old.items() <= f.links().items()
        f.link("-d", *edge)
    f.shutdown()


def workflow(f, st, mode):
    from pathlib import Path

    sys.modules.pop("check", None)
    sys.path.insert(0, "tests/m1")
    from patch import Panel, f as wayland, it
    import os

    it.CLI = Path(os.environ.get("SHOAL_GUI_CLI", "target/debug/shoal")).resolve()
    it.OUT = out
    screen = wayland.display(st)
    f.launch()
    f.stage()
    base = ready(f)

    def attach(*args):
        return f.start(*args, "--session", "studio", "--attach")

    def panel(s):
        return Panel(
            attach,
            screen,
            f.env,
            f.socket,
            expected=[
                len(s["nodes"]),
                sum(len(n["inputs"]) + len(n["outputs"]) for n in s["nodes"]),
                len(s["links"]),
            ],
        )

    if mode == "daily":
        old_live = f.links()
        import subprocess as sp

        d = panel(base)
        assert not d.view["patching"]
        d.button("mode")
        if "rack0" in d.view["buttons"]:
            d.button("racks")
        master = next(w for w in base["muted_workers"] if w["name"] == "Master")
        node = master["binding"]["node"]["id"]
        d.send("frame")
        initial = d.point(node)
        print("master", node, initial)
        d.pointer("move", initial)
        d.send("wheel 1")
        d.send("frame")
        for i in range(2):
            if i:
                # Keep the inspector open across the resize.
                sp.run(
                    ["swaymsg", "output HEADLESS-1 mode 1600x960"],
                    env=screen,
                    check=True,
                )
                end = time.monotonic() + 3
                while d.view["size"][1] != 736:
                    d.send("frame")
                    assert time.monotonic() < end
                d.pointer("move", d.point(node))
                d.send("wheel 1")
                d.send("frame")
            pt = d.point(node)
            for _ in range(2):
                d.pointer("down", pt)
                d.pointer("up", pt)
            d.send("frame")
            assert d.view["workspace"] == master["id"], d.view["buttons"]
            d.button("tab_mixer")
            d.button("source0")
            d.send("frame")
            assert ("value" in d.view["buttons"]) == ("live_studio" in base)
            d.button("output0")
            d.send("frame")
            assert "value" in d.view["buttons"]
            if not i:
                d.capture("owner-mixer")
            d.button("back_graph")
            d.send("frame")
        # Saving layout and managing bookmarks must work in the default
        # view, with no permission to patch audio.
        if "live_studio" in base:
            d.close()
            d = panel(f.wait())
            assert not d.view["patching"]
        # Save through the native close request, then verify on a new attachment.
        pt = d.point(node)
        d.pointer("down", pt)
        moved = (pt[0] - 36, pt[1] + 21)
        d.pointer("move", moved)
        d.pointer("up", moved)
        d.send("frame")
        expected = d.view["positions"][str(node)]
        assert d.view["session"]["dirty"]
        d.button("views")
        d.button("bookmark_name")
        d.send("text Mixing")
        d.button("bookmark")
        if "live_studio" in base:
            d.button("bookmark_name")
            d.send("text Second")
            d.button("bookmark")
        d.button("session_close")
        sp.run(["swaymsg", "kill"], env=screen, check=True)
        d.button("save_exit")
        assert d.proc.wait(5) == 0
        saved = json.loads(f.session.read_text())
        assert saved["bookmarks"][0]["name"] == "Mixing"
        assert saved["routes"] == f.doc["routes"]
        assert saved["racks"] == f.doc["racks"]
        assert saved["revision"] == base["revision"] + 1
        d = panel(f.wait())
        assert d.view["positions"][str(node)] == expected
        if "live_studio" in base:
            assert len(saved["bookmarks"]) == 2
            d.button("views")
            for i in [0, 1, 0, 1]:
                d.button("recall" + str(i))
            d.capture("views")
            d.button("session_close")
            assert not d.view["patching"]
            pt = d.point(node)
            d.pointer("down", pt)
            d.pointer("move", (pt[0] + 45, pt[1] - 15))
            d.pointer("up", (pt[0] + 45, pt[1] - 15))
            d.send("frame")
            assert d.view["session"]["dirty"]
            d.send("save")
            d.send("frame")
            assert not d.view["session"]["dirty"]
            latest = json.loads(f.session.read_text())
            assert latest["revision"] == saved["revision"] + 1
            for field in ["routes", "racks", "chains", "bookmarks"]:
                assert latest[field] == saved[field]
            print("PASS view-mode move, close prompt, bookmark management and Ctrl+S")
        d.close()
        print(
            "double-click, gain permissions, editable trim, Save and close, layout restored"
        )
        assert old_live == f.links()
        f.shutdown()
        return
    if mode == "partial":
        d = panel(base)
        d.button("mode")
        f.link("-d", base["routes"][1]["links"][0]["token"]["id"])
        s = f.wait(
            lambda t: t["muted_workers"][0]["restart_required"]
            and len(t["links"]) == 36
        )
        assert s["routes"][1]["state"] == "paused"
        end = time.monotonic() + 3
        while d.view["links"] != 36:
            d.send("frame")
            assert time.monotonic() < end
        d.button("rack0")
        d.button("routes")
        d.send("frame")
        d.capture("partial")
        d.button("resume1")
        f.wait(lambda t: t["routes"][1]["state"] == "waiting")
        f.edit("rack-restart", base["muted_workers"][0]["id"])
        resumed = f.wait(
            lambda t: all(
                r["state"] == "satisfied" and r["links"][0]["state"] == "active"
                for r in t["routes"]
            ),
            timeout=5,
        )
        assert resumed["muted_workers"][0]["safety_mute"]
        after = ready(f)
        assert d.proc.poll() is None
        assert all(
            a["pid"] == b["pid"]
            for a, b in zip(base["muted_workers"][1:], after["muted_workers"][1:])
        )
        print(
            "GUI stayed attached, Resume accepted, replacement inhibited until review, peers unchanged"
        )
        d.close()
        f.shutdown()
        return
    if mode == "fault":
        from operations import inhibited

        d = panel(base)
        d.button("mode")
        f.cmd("?")
        assert inhibited(f)["fault"]
        f.cmd("!")
        f.wait(lambda t: len(t["nodes"]) == len(base["nodes"]) - 5)
        end = time.monotonic() + 5
        while True:
            d.send("frame")
            if (
                d.view["phase"] == "Live"
                and len(d.view["positions"]) == len(base["nodes"]) - 5
            ):
                break
            assert time.monotonic() < end, d.view["phase"]
        assert not d.view["patching"]
        d.capture("fault")
        d.close()
        f.shutdown()
        return
    f.cmd("N" if mode == "target" else "b")
    default = ("browser:monitor_FL", "null_sink:playback_FL")
    f.link(*default)
    s = f.wait(lambda s: len(s["links"]) == 42)
    old = f.links()
    nodes = {p["props"]["node.name"]: k for k, p in by(f.dump(), "Node").items()}
    d = panel(s)
    d.button("mode")
    d.send("frame")
    assert d.view["patching"], d.view["buttons"]
    d.pairing(True)
    d.pointer("move", (35, 600))
    for _ in range(7):
        d.send("wheel 1")

    def coords(name):
        return d.point(nodes["browser"], 362, 62), d.point(nodes[name], 0, 62)

    def enable_confirmation():
        d.button("sessions")
        d.button("settings")
        d.button("confirm_external")
        d.button("session_close")
        assert json.loads((f.root / "shoal/interface.json").read_text())[
            "confirm_external_disconnect"
        ]

    if mode == "delete":
        f.link("browser:monitor_FR", "null_sink:playback_FR")
        f.wait(lambda t: len(t["links"]) == 43)
        d.send("frame")
        d.finish(d.drag(*coords("games_sink")))
        saved = f.wait(lambda t: len(t["links"]) == 45)
        # Separate the two paths which initially lie exactly on top of each other.
        pt = d.point(nodes["null_sink"])
        d.pointer("down", pt)
        d.pointer("move", (pt[0], pt[1] - 96))
        d.pointer("up", (pt[0], pt[1] - 96))
        d.send("frame")
        d.send("save")
        d.send("frame")
        f.wait()
        before = f.session.read_bytes()

        def select_pair():
            for row in (62, 86):
                a, b = d.point(nodes["browser"], 362, row), d.point(
                    nodes["null_sink"], 0, row
                )
                pt = tuple((x + y) / 2 for x, y in zip(a, b))
                if row == 62:
                    d.click(pt)
                else:
                    d.pointer("add", pt)
                    d.pointer("unadd", pt)
            d.send("frame")
            assert len(d.view["selected_links"]) == 2

        d.send("frame")
        select_pair()
        d.send("delete")
        d.finish(time.monotonic())
        after = f.wait(lambda t: len(t["links"]) == 43)
        assert f.session.read_bytes() == before
        assert [r["links"] for r in saved["routes"]] == [
            r["links"] for r in after["routes"]
        ]
        print("PASS external stereo Delete preserved saved Games links and document")
        enable_confirmation()
        for ch in ("FL", "FR"):
            f.link("browser:monitor_" + ch, "null_sink:playback_" + ch)
        f.wait(lambda t: len(t["links"]) == 45)
        d.send("frame")
        select_pair()
        d.send("delete")
        d.button("cancel")
        assert len(f.links()) == 45
        d.send("delete")
        d.button("external_confirm")
        d.finish(time.monotonic())
        f.wait(lambda t: len(t["links"]) == 43)
        assert f.session.read_bytes() == before
        print("PASS one optional prompt for both external wires, cancel and confirm")
        # Remove both saved paths with an unrelated external wire in one selection.
        f.link(*default)
        f.wait(lambda t: len(t["links"]) == 44)
        d.send("frame")
        for name, row in [("null_sink", 62), ("games_sink", 62), ("games_sink", 86)]:
            a, b = d.point(nodes["browser"], 362, row), d.point(nodes[name], 0, row)
            pt = tuple((x + y) / 2 for x, y in zip(a, b))
            if name == "null_sink":
                d.click(pt)
            else:
                d.pointer("add", pt)
                d.pointer("unadd", pt)
        d.send("frame")
        assert len(d.view["selected_links"]) == 3, d.view["selected_links"]
        d.send("delete")
        d.button("external_confirm")
        d.finish(time.monotonic())
        f.wait(lambda t: len(t["links"]) == 41 and len(t["routes"]) == 39)
        print("PASS mixed selection removed saved pair and external link")
        d.close()
        f.shutdown()
        return
    if mode == "target":
        a, b = coords("desktop_sink")
        d.pointer("down", a)
        d.pointer("move", b)
        d.pointer("up", b)
        d.send("frame")
        d.capture("scope")
        d.button("scope_save")
        f.wait(lambda t: len(t["links"]) == 44)
        doc = json.loads(f.session.read_bytes())
        assert doc["schema"] == 6 and all(
            r["include_target"]["virtual"]["name"] == "null_sink"
            for r in doc["routes"][39:]
        )
        assert old.items() <= f.links().items()
        d.close()
        f.cmd("C")
        f.wait(lambda t: len(t["links"]) == 41)
        f.shutdown()
        print("PASS declared consent, stereo and Null preserved")
        return
    start = d.drag(*coords("chrome_sink"), "drag")
    print("saved", d.finish(start), d.view["result"])
    s = f.wait(lambda s: len(s["links"]) == 44)
    assert old.items() <= f.links().items()
    print(json.loads(f.session.read_text())["nodes"][-1])
    d.capture("remember")
    doc = json.loads(f.session.read_text())
    assert (
        len(doc["routes"]) == 41
        and doc["nodes"][-1]["selector"]["application"]["id"]
        == "process:7:browser:Browser"
    )
    if mode == "review":
        for i in (39, 40):
            f.link("-d", s["routes"][i]["links"][0]["token"]["id"])
            s = f.wait(lambda t: t["routes"][i]["state"] == "paused")
        d.button("routes")
        end = time.monotonic() + 4
        while not {"resume39", "resume40"} <= set(d.view["buttons"]):
            d.send("frame")
            assert time.monotonic() < end, d.view["buttons"]
        d.capture("review")
        for i in (39, 40):
            d.button("resume" + str(i))
            f.wait(lambda t: t["routes"][i]["state"] == "satisfied")
            d.send("frame")
        assert old.items() <= f.links().items()
        d.send("frame")
        d.button("routes")
        d.send("frame")
        d.close()
        f.cmd("P")
        f.wait(lambda s: len(s["links"]) == 41)
        f.shutdown()
        print("both paused channels immediately accessible and resumed")
        return
    d.button("remember")
    d.pairing(False)
    print("temporary", d.finish(d.drag(*coords("music_sink"))), d.view["result"])
    s = f.wait(lambda s: len(s["links"]) == 45)
    assert json.loads(f.session.read_text()) == doc
    enable_confirmation()
    d.click(tuple((a + b) / 2 for a, b in zip(*coords("null_sink"))))
    d.button("external_remove")
    d.button("cancel")
    assert len(f.links()) == 45
    d.button("external_remove")
    f.cmd("t")
    end = time.monotonic() + 3
    while d.view["modal"]:
        d.send("frame")
        assert time.monotonic() < end
    assert len(f.links()) == 45
    print("stale external consent cancelled")
    d.button("external_remove")
    d.send("frame")
    d.capture("external")
    d.button("external_confirm")
    print("external", d.finish(time.monotonic()), d.view["result"])
    f.wait(lambda s: len(s["links"]) == 44)
    assert json.loads(f.session.read_text()) == doc
    d.close()
    f.cmd("P")

    def count(n):
        return f.wait(lambda s: len(s["links"]) == n)

    count(41)
    f.cmd("b")
    s = count(43)
    assert all(r["links"][0]["owner"] == "service" for r in s["routes"][39:])
    print("returned", [(r["state"], r["reason"]) for r in s["routes"][39:]])
    previous = f.links()
    f.cmd("j")
    t = count(45)
    assert previous.items() <= f.links().items()
    assert all(
        r["state"] == "satisfied" and len(r["links"]) == 2 for r in t["routes"][39:]
    )
    print("overlapping streams", t["routes"][-1]["reason"])
    f.cmd("C")
    s = f.wait(lambda s: len(s["nodes"]) == len(base["nodes"]) + 1)
    assert previous == f.links()
    route = s["routes"][-1]
    f.link("-d", route["links"][0]["token"]["id"])
    assert count(42)["routes"][-1]["intent"]["paused"]
    f.cmd("P")
    count(41)
    f.shutdown()
    f.launch()
    f.edit("activate")
    count(41)
    if "live_studio" not in base:
        assert f.edit("owner-arm", allow=(1,))["owner_preview"]["armed"]
    f.cmd("b")
    s = count(42)
    assert s["routes"][-1]["intent"]["paused"]
    f.edit("resume", route["intent"]["key"])
    s = count(43)
    assert all(w["render_permitted"] for w in s["muted_workers"])
    for r in s["routes"][39:]:
        f.edit("forget", r["intent"]["key"], "--release")
        f.wait()
    count(41)
    print("service restart, deliberate pause, explicit resume and forget passed")
    f.shutdown()


def ownership(f):
    """No blanket adoption. Delete needs reviewed identity, consent and an unsaved wire."""
    edge = ("app4:monitor_FL", "chrome_sink:playback_FL")
    f.launch()
    f.stage()
    s = ready(f)
    original = f.links()
    f.link(*edge)
    s = f.wait(lambda s: len(s["links"]) == 42)
    new = set(f.links()) - set(original)
    assert len(new) == 1
    w = next(l for l in s["links"] if l["token"]["id"] in new)
    assert not w["owned"]
    a, b = w["from"], w["to"]
    label = f'App4 #{a[0]["id"]} / monitor_FL [FL] #{a[1]["id"]} to Chrome sink #{b[0]["id"]} / playback_FL [FL] #{b[1]["id"]}'
    leg = dict(pair=[a, b], existing=w["token"], contributors=[], label=label)
    review = dict(token=w["token"], serial=w["serial"], leg=leg)
    arg = json.dumps(review)
    expect = s["expect"]
    f.call("unlink-external", arg, "--release", "--expect", expect, allow=(2,))
    f.edit("unlink-external", arg, allow=(2,))
    f.edit(
        "unlink-external",
        json.dumps(dict(review, serial=review["serial"] + 1)),
        "--release",
        allow=(2,),
    )
    plan = json.dumps(dict(legs=[leg], stereo=False, remove=False))
    f.edit("manage", plan)
    t = f.wait(lambda s: len(s["routes"]) == 40)
    assert t["routes"][-1]["links"][0]["owner"] == "external"
    live = f.links()
    f.edit("unlink-external", arg, "--release", allow=(2,))
    f.edit("forget", t["routes"][-1]["intent"]["key"])
    assert f.links() == live
    f.link("-d", *edge)
    f.wait(lambda s: len(s["links"]) == 41)
    f.link(*edge)
    f.wait(lambda s: len(s["links"]) == 42)
    f.edit("unlink-external", arg, "--release", expect=expect, allow=(3,))
    f.edit("unlink-external", arg, "--release", allow=(2,))
    assert len(f.links()) == 42 and original.items() <= f.links().items()
    f.link("-d", *edge)
    f.wait(lambda s: len(s["links"]) == 41)
    print(
        "external match, permission, serial, saved rule, replacement and stale review passed"
    )
    f.shutdown()


def scope(f):
    """An independently made wire can be valid without being a permitted studio edit."""
    edge = ("app4:monitor_FL", "mic_sink:input_FL")
    f.launch()
    f.stage()
    f.link(*edge)
    f.wait(lambda s: len(s["links"]) == 42)
    s = ready(f)
    assert all(w["render_permitted"] for w in s["muted_workers"])
    f.link("-d", *edge)
    f.wait(lambda s: len(s["links"]) == 41)
    nodes = {p["props"]["node.name"]: k for k, p in by(f.dump(), "Node").items()}
    app = next(n for n in s["nodes"] if n["node"]["id"] == nodes["app4"])
    a = [app["node"], app["outputs"][0]]
    route = s["routes"][1]
    b = route["pair"][1]
    label = (
        f'App4 #{a[0]["id"]} / monitor_FL [FL] #{a[1]["id"]} to '
        + route["last"].split(" to ")[-1]
    )
    leg = dict(
        pair=[a, b],
        existing=None,
        contributors=[route["links"][0]["token"]],
        label=label,
    )
    plan = json.dumps(dict(legs=[leg], stereo=False, remove=False))
    for op in ["patch", "patch-once"]:
        refusal = f.edit(op, plan, allow=(2,))
        assert "application streams" in refusal["message"], refusal
    assert f.wait()["submissions"] == s["submissions"]
    print(
        "external contributor permitted at arm, equivalent out-of-scope studio edits refused"
    )
    # Use real rack output rather than the forwarded virtual source.
    tap = (route["pair"][0][1]["id"], "null_sink:playback_FL")
    f.link(*tap)
    t = f.wait(lambda t: len(t["links"]) == 42)
    assert all(
        w["pid"] == a["pid"] and w["render_permitted"]
        for w, a in zip(t["muted_workers"], s["muted_workers"])
    )
    f.link("-d", *tap)
    f.wait(lambda t: len(t["links"]) == 41)
    print("processed output tap preserved workers")
    f.shutdown()


def feedback(f):
    f.launch()
    f.stage()
    s = ready(f)
    # A real return through the virtual source closes Voice's wet loop.
    dest = s["routes"][0]["pair"][1][1]["id"]
    source = s["routes"][14]["pair"][0][1]["id"]
    old = f.links()
    f.link(source, dest)
    t = f.wait(
        lambda t: t["muted_workers"][0]["restart_required"] and len(t["links"]) == 36
    )
    assert all(
        w["pid"] == a["pid"] and w["render_permitted"]
        for w, a in zip(t["muted_workers"][1:], s["muted_workers"][1:])
    )
    assert f.links().items() <= old.items()
    assert any("feedback" in r["reason"].lower() for r in t["routes"])
    print("feedback isolated", t["muted_workers"][0]["fault"])
    f.shutdown()


if __name__ == "__main__":
    import argparse
    from pathlib import Path

    cases = {"ownership": ownership, "feedback": feedback, "scope": scope}
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "case",
        nargs="?",
        default="incident",
        choices=[
            "target",
            "review",
            "daily",
            "incident",
            "workflow",
            "fault",
            "partial",
            *cases,
        ],
    )
    parser.add_argument(
        "--legacy",
        action="store_true",
        help="Reproduce the old trip with the archived socket pin on the same private server",
    )
    args = parser.parse_args()
    with ExitStack() as st:
        f = Preview(st)
        if args.case == "incident":
            if args.legacy:
                f.base[0] = Path("target/owner/voice/release-socket/shoal").resolve()
            incident(f, args.legacy)
        elif args.case in cases:
            cases[args.case](f)
        else:
            workflow(f, st, args.case)
