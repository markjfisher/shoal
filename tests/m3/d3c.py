"""Reviewed maps in isolated, muted private studios."""

from contextlib import ExitStack
from copy import deepcopy
from pathlib import Path
from uuid import uuid4
import json, sys, time
from d3a import resize
from d3b import (
    setup,
    it,
    Fixture,
    worker,
    matrix,
    plan,
    output,
    change,
    disk,
    snapshot,
    identity,
)

it.OUT = Path("target/d3c")
it.OUT.mkdir(exist_ok=True)
a, b, c = [x["port"]["id"] for x in plan["inputs"]]
gain, mix = [x["id"] for x in plan["stages"]]
cue = plan["outputs"][1]["port"]["id"]


def row(out, *pairs, dry=None):
    return dict(
        output=out,
        sends=[dict(source=k, coefficient=x) for k, x in pairs],
        dry_input=dry,
    )


def edit(*rows, id=matrix):
    return json.dumps(dict(rack=id, outputs=rows))


def review(f, arg):
    return f.call("rack-map-preview", arg)["expect"]


def commit(f, arg):
    old = disk(f)
    ret = f.edit("rack-map", arg, expect=review(f, arg))
    assert ret["revision"] == old["revision"] + 1
    assert json.loads(f.session.with_suffix(".previous.json").read_text()) == old
    old["revision"] += 1
    cmd = json.loads(arg)
    rack = next(r["plan"] for r in old["racks"] if r["plan"]["id"] == cmd["rack"])
    for v in cmd["outputs"]:
        o = next(x for x in rack["outputs"] if x["port"]["id"] == v["output"])
        o.update(sends=v["sends"], dry_input=v["dry_input"])
    assert disk(f) == old


def shapes(stack):
    f = Fixture(stack)
    f.service()
    empty = edit(row(output), row(cue))
    commit(f, empty)
    f.edit("activate")
    s = f.settled(3)
    f.audit()
    unity = edit(row(output, (a, 1)), row(cue, (b, 1)))
    commit(f, unity)
    commit(
        f,
        edit(
            row(output, (b, -1), (a, 1), (gain, 0), (mix, -0.5), dry=c),
            row(cue, (a, 1), dry=a),
        ),
    )
    commit(f, edit(row(output, (a, 1), (mix, -0.5), (b, -1), dry=None)))
    before = snapshot(f)
    for wrong in [
        edit(row(output, (c, 1), (c, 1))),
        edit(row(output, dry=gain)),
        edit(row(output, (b, 0))),
        edit(row(output, (output, 1))),
        edit(row(cue), row(cue)),
        edit(row(output, (c, 2))),
        edit(row(output, (str(uuid4()), 1))),
        edit(dict(row(output), mute=False)),
    ]:
        f.call("rack-map-preview", wrong, allow=(2,))
    token = review(f, empty)
    f.edit("rack-map", edit(row(output)), expect=token, allow=(2,))
    f.call("rack-map", empty, "--expect", token, allow=(2,))
    assert snapshot(f) == before
    assert identity(f.wait()) == identity(s) and not f.audit()
    f.check(f.wait())
    f.edit("rack-commit", change(-7))
    f.edit("rack-map", empty, expect=token, allow=(3,))
    saved = disk(f)
    f.stop()
    f.service()
    assert disk(f) == saved
    f.stop()
    print(
        "PASS empty, unity, asymmetric, split, cross, ordered sum, zero, inverse, removed tap, stale and exact reopen"
    )


def graphical(stack):
    f, d, launch = setup(stack)
    f.edit("activate")
    initial = f.settled(3)
    d.wait(lambda v: v["ports"] == 98)
    d.button("open_rack0")
    d.wait(lambda v: "edit_map" in v["buttons"])
    f.audit()
    before = snapshot(f)

    def button(key):
        d.button(key)
        if key in ["review_map", "edit_map", "cancel_map", "save_map"]:
            time.sleep(0.28)
            d.send("frame")

    def propose():
        for k in ["edit_map", "remove_send0", "dry0", "review_map"]:
            button(k)
        assert "save_map" in d.view["disabled"]

    propose()
    d.shot("dry")
    button("cancel_map")
    assert snapshot(f) == before
    propose()
    button("map_checked")
    d.action("save_map")
    d.wait(lambda v: v["racks"]["revision"] == disk(f)["revision"])

    def out():
        return disk(f)["racks"][0]["plan"]["outputs"][0]

    assert (
        not out()["sends"]
        and out()["dry_input"]
        and out()["mute"]
        and not out()["bypass"]
        and out()["trim_db"] == -6
    )
    for i in [1, 2]:
        button("parameter" + str(i))
        button("switch")
        if i == 2:
            button("review_dry")
        d.action("save_target")
        d.wait(lambda v: v["racks"]["revision"] == disk(f)["revision"])
    assert out()["bypass"] and not out()["mute"]
    for k in ["edit_map", "add_send0", "dry_none", "review_map"]:
        button(k)
    d.shot("bypassed")
    button("map_checked")
    d.action("save_map")
    d.wait(lambda v: v["racks"]["revision"] == disk(f)["revision"])
    assert out()["bypass"] and not out()["mute"] and out()["dry_input"] is None
    button("back_graph")
    button("open_rack2")
    for width, height in [(1920, 1080), (3840, 2160)]:
        if width == 3840:
            resize(d, width, height)
            for _ in range(2):
                d.send("larger")
                time.sleep(0.15)
        for k in [
            "edit_map",
            "add_send0",
            "add_send2",
            "up2",
            "dry2",
            "dest1",
            "add_send0",
            "dest0",
        ]:
            button(k)
        d.shot("mix" + str(width))
        button("review_map")
        d.shot("review" + str(width))
        if width == 1920:
            button("cancel_map")
    button("map_checked")
    d.action("save_map")
    d.wait(lambda v: v["racks"]["revision"] == disk(f)["revision"])
    o = disk(f)["racks"][2]["plan"]["outputs"]
    assert [x["source"] for x in o[0]["sends"]] == [mix, c, a] and o[0][
        "dry_input"
    ] == c
    assert [x["source"] for x in o[1]["sends"]] == [b, a]
    assert identity(f.wait()) == identity(initial) and not f.audit()
    f.check(f.wait())
    d.close()
    f.stop()
    print(
        "PASS cancelled and saved named mic, requested unmute, active bypass to silence, ordered two-output map, registry stable"
    )


def risks(stack):
    f = Fixture(stack)
    f.configure([])
    f.service()
    f.edit("activate")
    s = f.wait(lambda s: all(w["binding"] for w in s["muted_workers"]))
    ports = worker(s)["binding"]["ports"]
    before = snapshot(f)
    arg = edit(row(output, (a, 0), dry=a))
    token = review(f, arg)
    f.link(ports[3][1]["id"], "recorder_sink:playback_FL")
    f.link("recorder_sink:monitor_FL", ports[0][1]["id"])
    links = f.links()
    f.wait(lambda s: len(s["links"]) == len(links))
    f.edit("rack-map", arg, expect=token, allow=(3,))
    v = f.call("rack-map-preview", arg, allow=(2,))
    assert "feedback" in v["message"].lower()
    assert f.links() == links and snapshot(f) == before
    f.stop()
    print(
        "PASS monitor loop, muted zero and dry, stale review on foreign changes, external ownership"
    )


def limit(stack):
    f = Fixture(stack)
    doc = disk(f)
    doc["routes"] = []
    r = doc["racks"][2]["plan"]
    r["stages"] = []
    r["inputs"] = [
        dict(port=dict(id=str(uuid4()), label=f"Input {i}", channel=None), gain_db=0)
        for i in range(33)
    ]
    r["outputs"] = [
        dict(
            port=dict(id=str(uuid4()), label=f"Output {i}", channel=None),
            sends=[],
            trim_db=0,
            dry_input=None,
            mute=True,
            bypass=False,
        )
        for i in range(32)
    ]
    f.session.write_text(json.dumps(doc))
    f.service()
    sends = [(x["port"]["id"], 1) for x in r["inputs"]]
    commit(f, edit(*(row(o["port"]["id"], *sends[:32]) for o in r["outputs"])))
    before = snapshot(f)
    reply = f.call(
        "rack-map-preview", edit(row(r["outputs"][0]["port"]["id"], *sends)), allow=(2,)
    )
    assert "Limit" in reply["message"], reply
    assert snapshot(f) == before
    f.stop()
    print("PASS 1024 sends saved, 1025 refused")


def failed(stack):
    f = Fixture(stack)
    f.service()
    before = disk(f)
    arg = edit(row(output), row(cue))
    token = review(f, arg)
    backup = f.session.with_suffix(".previous.json")
    backup.unlink(missing_ok=True)
    backup.mkdir()
    f.edit("rack-map", arg, expect=token, allow=(4,))
    assert disk(f) == before
    f.call("rack-map-preview", arg, allow=(2,))
    f.edit("stop", "--release", expect=f.call("rack-preview", allow=(4,))["expect"])
    assert f.p.wait(3) == 0
    print("PASS publication failure, no partial output changes")


if __name__ == "__main__":
    for case in sys.argv[1:] or ["shapes", "graphical", "risks", "limit", "failed"]:
        with ExitStack() as stack:
            globals()[case](stack)
