"""Application fan-out on the isolated owner replica, including pre-dispatch churn."""

import json
import os
import time
from pathlib import Path

from check import ExitStack, Preview, by


def setup(f, stale, existing=False):
    doc = f.doc
    doc["nodes"].append(
        dict(
            key="player",
            position=None,
            selector={
                "application": {
                    "class": "Stream/Output/Audio",
                    "id": "process:7:browser:Browser",
                    "stream": "Playback",
                }
            },
        )
    )
    for ch in ("FL", "FR"):
        doc["routes"].append(
            dict(
                key="saved-" + ch,
                paused=None,
                output=dict(
                    node="player", port="monitor_" + ch, channel=ch, media="audio"
                ),
                input=dict(
                    node="chrome_sink", port="playback_" + ch, channel=ch, media="audio"
                ),
            )
        )
    f.session.write_text(json.dumps(doc))
    if stale:
        f.base[0] = Path(os.environ["SHOAL_GUI_CLI"]).resolve()
        f.env["SHOAL_DISPATCH_SIGNAL"] = str(f.root / "dispatch")
        f.env["SHOAL_DELAY_DISPATCH"] = "1"  # Existing service-qa dispatch barrier.
    if existing:
        f.cmd("b")
        f.link("browser:monitor_FL", "chrome_sink:playback_FL")
        f.link("browser:monitor_FR", "null_sink:playback_FR")
        f.cmd("j")
    f.launch()
    f.edit("activate")
    if existing:
        return stereo(f, 2)
    s = f.wait(
        lambda s: len(s["links"]) == 41
        and all(r["state"] == "satisfied" for r in s["routes"][:39]),
        timeout=30,
    )
    if "live_studio" in s:
        return f.wait(lambda s: all(w["render_permitted"] for w in s["muted_workers"]))
    assert all(
        w["safety_mute"] and not w["render_permitted"] for w in s["muted_workers"]
    )
    assert all(r["state"] == "waiting" for r in s["routes"][39:])
    if not stale:
        assert f.edit("owner-arm", allow=(1,))["owner_preview"]["armed"]
    return s


def stereo(f, n):
    s = f.wait(
        lambda s: all(
            r["state"] == "satisfied" and len(r["links"]) == n for r in s["routes"][39:]
        ),
        timeout=6,
    )
    assert s["code"] == 0 and not s["fault"]
    graph = f.dump()
    nodes, ports, links = (by(graph, k) for k in ("Node", "Port", "Link"))
    browsers = {i for i, v in nodes.items() if v["props"]["node.name"] == "browser"}
    assert len(browsers) == n
    for row, ch in zip(s["routes"][39:], ("FL", "FR")):
        sources = set()
        for link in row["links"]:
            l = links[link["token"]["id"]]
            assert l["props"]["object.serial"] == link["serial"]
            assert nodes[l["input-node-id"]]["props"]["node.name"] == "chrome_sink"
            assert ports[l["output-port-id"]]["props"]["port.name"] == "monitor_" + ch
            assert ports[l["input-port-id"]]["props"]["port.name"] == "playback_" + ch
            sources.add(l["output-node-id"])
        assert sources == browsers
    assert len(json.loads(f.session.read_text())["routes"]) == 41
    return s


def overlap(f):
    base = f.links()
    for first, second, leave, last in [
        ("b", "j", "P", "C"),
        ("j", "b", "P", "C"),
        ("b", "j", "C", "P"),
    ]:
        f.cmd(first)
        stereo(f, 1)
        for ch in ("FL", "FR"):
            f.link("browser:monitor_" + ch, "null_sink:playback_" + ch)
        old = f.links()
        f.cmd(second)
        stereo(f, 2)
        assert old.items() <= f.links().items()
        f.cmd(leave)
        stereo(f, 1)
        if leave == second:
            assert old == f.links()
        f.cmd(last)
        f.wait(lambda s: all(r["state"] == "waiting" for r in s["routes"][39:]))
        assert f.links() == base
        print("stereo, Null retained, departure", first, second, leave, last)
    f.cmd("b")
    f.cmd("j")
    s = stereo(f, 2)
    saved = f.links()
    k = s["routes"][-2]["links"][0]["token"]["id"]
    f.link("-d", k)
    saved.pop(k)
    s = f.wait(lambda s: s["routes"][-2]["state"] == "paused")
    assert s["code"] == 1 and s["routes"][-2]["reason"].startswith("Diverged")
    assert len(s["routes"][-1]["links"]) == 2 and saved == f.links()
    f.cmd("t")
    assert (
        f.wait(lambda t: t["observation"] > s["observation"])["submissions"]
        == s["submissions"]
    )
    assert saved == f.links()
    f.edit("resume", "saved-FL")
    stereo(f, 2)
    assert saved.items() <= f.links().items()
    print("one removed FL reported partial, siblings untouched, explicit resume")
    for ch in ("FL", "FR"):
        f.edit("forget", "saved-" + ch, "--release")
        f.wait()
    assert base == f.links()
    f.cmd("P")
    f.cmd("C")


def external(f):
    s = setup(f, False, existing=True)
    left = s["routes"][-2]["links"]
    assert sorted(l["owner"] for l in left) == ["external", "service"]
    external_links = {
        l["token"]["id"]: l["serial"] for l in s["links"] if not l["owned"]
    }
    assert len(external_links) == len(f.original) + 2
    for ch in ("FL", "FR"):
        f.edit("forget", "saved-" + ch, "--release")
        f.wait()
    assert external_links.items() <= f.links().items()
    assert len(f.links()) == 43
    f.cmd("P")
    f.cmd("C")
    f.wait(lambda t: len(t["links"]) == 41)
    print(
        "two initial streams, preexisting audible and Null links retained through forget"
    )


def interrupted(f, base):
    gate = f.root / "dispatch"
    gate.unlink()
    f.cmd("b")
    end = time.monotonic() + 4
    while not gate.exists():
        assert time.monotonic() < end
    # A second matching stream arrives while the first FL creation is still queued.
    f.cmd("j")
    s = stereo(f, 2)
    extra = s["submissions"] - base["submissions"]
    assert extra > 4, extra
    print("stale FL before dispatch, submissions", extra, "confirmed links 4")
    f.cmd("C")
    f.cmd("P")
    f.wait(lambda t: len(t["links"]) == 41)


if __name__ == "__main__":
    with ExitStack() as st:
        f = Preview(st)
        external(f)
        f.shutdown()
    for stale in (False, True):
        with ExitStack() as st:
            f = Preview(st)
            base = setup(f, stale)
            if stale:
                interrupted(f, base)
            else:
                overlap(f)
            f.shutdown()
