"""D3b real GUI and CLI control checks against private, silence-only workers."""

from contextlib import ExitStack
from pathlib import Path
import json, sys, time
from copy import deepcopy
from uuid import uuid4
from d2 import setup, it, worker, matrix, studio, Fixture

it.OUT = Path("target/d3b")
it.OUT.mkdir(exist_ok=True)
plan = studio["racks"][2]["plan"]
output = plan["outputs"][0]["port"]["id"]


def change(*values, addr=None):
    return json.dumps(
        dict(
            address=addr or dict(rack=matrix, processor=output, key="trim"),
            values=values,
        )
    )


def disk(f):
    return json.loads(f.session.read_text())


def snapshot(f):
    return [
        (p.name, p.stat().st_mtime_ns, p.read_bytes())
        for p in sorted(f.session.parent.glob("*.json"))
    ]


def identity(s):
    return (
        [(w["pid"], w["generation"], w["binding"]) for w in s["muted_workers"]],
        s["links"],
        [r["intent"] for r in s["routes"]],
    )


def transient(d):
    return d["racks"]["workers"][2]["transient"]


def graphical(stack):
    f, d, launch = setup(stack)
    viewer = launch()
    viewer.button("open_rack2")
    d.button("rack_activate")
    d.apply()
    s = f.settled(3)
    d.wait(lambda v: v["ports"] == 98)
    d.button("rack2")
    d.send("frame")
    node = worker(s)["binding"]["node"]["id"]
    a = d.point(node)
    b = a[0] + 12, a[1] + 5
    for op, pos in [("down", a), ("move", b), ("up", b)]:
        d.pointer(op, pos)
    d.wait(lambda v: v["session"]["dirty"])
    d.button("inspect_open")
    d.wait(lambda v: "value" in v["buttons"])
    f.audit()
    baseline = snapshot(f)
    d.shot("trim")
    d.button("source0")
    d.text("value", "-11")
    d.send("enter")
    d.send("frame")
    d.shot("draft")
    assert snapshot(f) == baseline and not transient(d.view)
    d.action("temporary")
    for win in [d, viewer]:
        win.wait(lambda v: transient(v) and transient(v)["target"] == -11)
    viewer.shot("viewer")
    d.shot("held")
    d.action("cancel_target")
    d.wait(lambda v: not transient(v))
    assert snapshot(f) == baseline
    d.button("output0")
    d.text("value", "-10")
    d.send("enter")
    d.wait(lambda v: not v["pending"] and disk(f)["racks"][2]["plan"]["outputs"][0]["trim_db"] == -10)
    d.shot("saved")
    assert disk(f)["racks"][2]["plan"]["outputs"][0]["trim_db"] == -10

    def save(button="save_target"):
        previous = disk(f)
        d.action(button)
        saved = disk(f)
        assert saved["revision"] == previous["revision"] + 1
        assert (
            json.loads(f.session.with_suffix(".previous.json").read_text()) == previous
        )
        for win in [d, viewer]:
            win.wait(lambda v: v["racks"]["revision"] == saved["revision"])
            assert win.view["racks"]["saved"] == saved["racks"]
        assert d.view["session"]["dirty"]
        assert f.wait()["revision"] == saved["revision"]
        return saved["racks"][2]["plan"]

    for bad in ["25", "NaN", "-91"]:
        d.text("value", bad)
        previous = snapshot(f)
        d.send("enter")
        d.send("frame")
        assert snapshot(f) == previous and not d.view["pending"]
        d.send("escape")
    assert save("default")["outputs"][0]["trim_db"] == 0
    d.button("parameter1")
    d.button("switch")
    d.send("frame")
    assert "temporary" not in d.view["buttons"]
    assert not save()["outputs"][0]["mute"]
    d.button("parameter2")
    d.button("switch")
    d.send("frame")
    assert "save_target" in d.view["disabled"]
    d.shot("bypass")
    d.button("review_dry")
    assert save()["outputs"][0]["bypass"]
    d.button("source0")
    d.send("frame")
    x, y = d.view["buttons"]["slider"]
    before = snapshot(f)
    d.pointer("down", (x, y))
    for i in range(20):
        d.pointer("move", (x + i, y))
    d.pointer("up", (x + 19, y))
    d.send("frame")
    assert before == snapshot(f) and not transient(d.view)
    d.action("temporary")
    d.wait(lambda v: transient(v))
    target = transient(d.view)["target"]
    assert target != -3 and before == snapshot(f)
    assert save()["inputs"][0]["gain_db"] == target
    d.button("source3")
    d.text("value", "24")
    assert save()["stages"][0]["stage"]["gain"]["db"] == 24
    d.button("source4")
    d.button("parameter1")
    d.text("value", "-0.75")
    d.shot("stage")
    assert save()["stages"][1]["stage"]["mix"][1]["coefficient"] == -0.75
    d.button("cell4_0")
    for value in [0, -1]:
        rev = disk(f)["revision"]
        d.text("send_value", str(value))
        d.send("enter")
        d.wait(lambda v: v["racks"]["revision"] == rev + 1 and not v["pending"])
        assert (
            disk(f)["racks"][2]["plan"]["outputs"][0]["sends"][0]["coefficient"]
            == value
        )
    d.button("cell0_0")
    d.send("frame")
    assert "send_value" in d.view["buttons"]
    d.button("source0")
    before = snapshot(f)
    d.text("value", "-5")
    d.button("back_graph")
    time.sleep(0.25)
    d.button("discard_target")
    d.wait(lambda v: not v["workspace"])
    assert snapshot(f) == before and d.view["session"]["dirty"]
    saved = disk(f)
    d.send("save")
    d.wait(lambda v: not v["session"]["dirty"])
    assert disk(f)["racks"] == saved["racks"]
    assert identity(f.wait()) == identity(s) and not f.audit()
    print(
        "PASS GUI all kinds, slider, Enter, default, dry review, backups, cancel, navigation, layout"
    )
    d.button("inspect_open")
    d.button("source0")
    d.text("value", "-7")
    before = snapshot(f)
    d.action("temporary")
    viewer.wait(lambda v: transient(v))
    d.send("frame")
    d.proc.kill()
    f.wait(lambda s: not worker(s)["transient"], 3)
    assert before == snapshot(f)
    viewer.close()
    f.stop()
    f.service()
    fresh = launch()
    fresh.button("open_rack2")
    fresh.send("frame")
    assert (
        fresh.view["racks"]["saved"] == saved["racks"]
        and "value" not in fresh.view["buttons"]
    )
    fresh.close()
    f.stop()
    print("PASS GUI kill, reopen view-only")


def adjust(f, *values, addr=None):
    token = f.call("rack-preview")["expect"]
    proc = f.start(
        *f.base,
        "rack-adjust",
        change(*values, addr=addr),
        "--edit",
        "--expect",
        token,
        "--json",
    )
    reply = json.loads(proc.stdout.readline())
    assert reply["code"] == 0, reply
    return proc


def leases(stack):
    f = Fixture(stack)
    f.service()
    f.edit("rack-adjust", change(-6), allow=(2,))
    f.edit("rack-commit", change(-8))
    assert disk(f)["racks"][2]["plan"]["outputs"][0]["trim_db"] == -8
    f.edit("activate")
    initial = f.settled(3)
    assert (
        worker(initial)["audio_applied"] is None
        and worker(initial)["applied_sequence"] is None
    )
    before = snapshot(f)
    f.audit()
    f.edit("rack-adjust", change(*([1] * 257)), allow=(2,))
    for invalid in [
        change(25),
        change(-91),
        change(False),
        change(float("nan")),
        change(float("inf")),
        change(0, 1),
        change(
            0,
            addr=dict(
                rack=matrix, processor=studio["racks"][0]["plan"]["id"], key="gain"
            ),
        ),
    ]:
        f.edit("rack-commit", invalid, allow=(2,))
    f.call(
        "rack-commit",
        change(-9),
        "--expect",
        f.call("rack-preview")["expect"],
        allow=(2,),
    )
    f.edit("rack-commit", change(-9), expect="wrong-instance", allow=(3,))
    assert snapshot(f) == before and not f.audit()
    print(
        "PASS stopped save, read-only, foreign ID, invalid range/type, non-finite, stale, excess batch"
    )
    p = adjust(f, *([-5] * 255), -15)
    w = worker(f.wait())
    assert w["transient"]["target"] == -15 and w["coalesced"] == 255
    f.edit("rack-adjust", change(-4), allow=(2,))
    p.kill()
    f.wait(lambda s: worker(s)["transient"] is None, 3)
    assert before == snapshot(f)
    p = adjust(f, -7)
    start = time.monotonic()
    assert p.wait(34) == 0
    duration = time.monotonic() - start
    assert (
        29 < duration < 34 and worker(f.wait())["transient"] is None and not f.audit()
    )
    assert before == snapshot(f)
    print(
        "PASS 256 adjusted, 255 superseded, competing lease refused, kill, expiry seconds",
        round(duration, 3),
    )
    p = adjust(f, -7)
    old = f.call("rack-preview")["expect"]
    f.edit("rack-stop", matrix, "--release")
    assert p.wait(3) == 0
    f.gone()
    f.edit("rack-commit", change(-7), allow=(2,))
    assert snapshot(f) == before
    prior = disk(f)
    f.edit("rack-restart", matrix)
    restarted = f.settled(3)
    assert (
        worker(restarted)["transient"] is None
        and worker(restarted)["generation"] > w["generation"]
    )
    # C4 journals restored links. Compare all content across restart and
    # separately verify no writes from stale or quarantined requests.
    restored = disk(f)
    assert restored == dict(prior, revision=restored["revision"])
    print("C4 route restoration revisions", prior["revision"], restored["revision"])
    after = snapshot(f)
    f.edit("rack-commit", change(-7), expect=old, allow=(3,))
    assert worker(restarted)["audio_applied"] is None and snapshot(f) == after
    f.crash(restarted)
    quarantined = snapshot(f)
    f.edit("rack-commit", change(-9), allow=(2,))
    assert snapshot(f) == quarantined
    f.stop()
    print("PASS stop priority and generation retirement")


def concurrent(stack):
    from concurrent.futures import ThreadPoolExecutor

    f, d, launch = setup(stack)
    viewer = launch()
    viewer.button("open_rack2")
    f.edit("activate")
    initial = f.settled(3)
    d.wait(lambda v: v["ports"] == 98)
    d.button("open_rack2")
    d.button("source0")
    d.text("value", "-11")
    f.audit()
    rev = initial["revision"]
    token = f.call("rack-preview")["expect"]

    def run(value):
        return f.edit("rack-commit", change(value), expect=token, allow=(0, 3))

    with ThreadPoolExecutor(2) as pool:
        results = list(pool.map(run, [-9, -10]))
    assert sorted(r["code"] for r in results) == [0, 3]
    d.wait(
        lambda v: v["racks"]["revision"] == rev + 1
        and "save_target" not in v["buttons"]
    )
    d.shot("conflict")
    d.button("cancel_target")
    print("PASS exactly one competing commit", [r["code"] for r in results])
    start = time.monotonic()
    log = []
    for i in range(100):
        target = -(i % 19)
        result = f.edit("rack-commit", change(target))
        assert result["revision"] == rev + 2 + i
        for win in (d, viewer):
            win.wait(lambda v: v["racks"]["revision"] == rev + 2 + i)
            assert (
                win.view["racks"]["saved"][2]["plan"]["outputs"][0]["trim_db"] == target
            )
        assert disk(f)["racks"] == viewer.view["racks"]["saved"]
        log.append(f"{result['revision']},{target},{result['code']},yes,yes,yes")
    (it.OUT / "commits.csv").write_text(
        "revision,trim_db,code,editor,viewer,disk\n" + "\n".join(log) + "\n"
    )
    latest = f.wait()
    assert identity(latest) == identity(initial) and not f.audit()
    f.check(latest)
    print(
        "PASS 100 CLI commits, 200 GUI observations and 100 disk comparisons, revisions",
        rev + 2,
        latest["revision"],
        "seconds",
        round(time.monotonic() - start, 2),
    )
    viewer.close()
    d.close()
    f.stop()


def pressure(stack):
    f = Fixture(stack)
    session = disk(f)
    session["routes"] = []
    for i in range(2):
        r = deepcopy(studio["racks"][0])
        r["name"] = "Extra " + str(i)
        text = json.dumps(r)
        for id in [r["plan"]["id"]] + [
            v["port"]["id"] for side in ("inputs", "outputs") for v in r["plan"][side]
        ]:
            text = text.replace(id, str(uuid4()))
        session["racks"].append(json.loads(text))
        key = session["racks"][-1]["plan"]["id"]
        session["nodes"].append(
            dict(key=key, selector=dict(rack=dict(id=key)), position=None)
        )
    f.session.write_text(json.dumps(session))
    f.service()
    f.edit("activate")
    s = f.wait(lambda s: all(w["binding"] for w in s["muted_workers"]))
    before = snapshot(f)
    assert s["limits"]["adjustments"] == 4
    addresses = [
        dict(
            rack=r["plan"]["id"],
            processor=r["plan"]["outputs"][0]["port"]["id"],
            key="trim",
        )
        for r in session["racks"]
    ]
    clients = [adjust(f, -4, addr=a) for a in addresses[:4]]
    result = f.edit("rack-adjust", change(-5, addr=addresses[4]), allow=(2,))
    assert "limit" in result["message"]
    f.check(f.wait())
    f.stop()
    assert all(p.wait(3) == 0 for p in clients) and snapshot(f) == before
    print("PASS four held, fifth refused, stop at saturation and no writes")


def feedback(stack):
    f = Fixture(stack)
    f.configure([])
    f.service()
    f.edit("activate")
    s = f.wait(lambda s: all(w["binding"] for w in s["muted_workers"]))
    ports = worker(s)["binding"]["ports"]
    before = snapshot(f)
    token = f.call("rack-preview")["expect"]
    f.link(ports[3][1]["id"], "recorder_sink:playback_FL")
    f.link("recorder_sink:monitor_FL", ports[1][1]["id"])
    links = f.links()
    f.wait(lambda s: len(s["links"]) == len(links))
    bypass = change(True, addr=dict(rack=matrix, processor=output, key="bypass"))
    f.edit("rack-commit", bypass, expect=token, allow=(3,))
    reply = f.edit("rack-commit", bypass, allow=(2,))
    assert "feedback" in reply["message"].lower(), reply
    assert f.links() == links and snapshot(f) == before
    f.stop()
    print(
        "PASS stale review and dry monitor cycle refused, both external links preserved"
    )


def failure(stack):
    f = Fixture(stack)
    f.service()
    before = disk(f)
    backup = f.session.with_suffix(".previous.json")
    backup.unlink(missing_ok=True)
    backup.mkdir()
    reply = f.edit("rack-commit", change(-7), allow=(4,))
    assert disk(f) == before, reply

    def review():
        return f.call("rack-preview", allow=(4,))["expect"]

    f.edit("rack-commit", change(-8), expect=review(), allow=(4,))
    f.edit("stop", "--release", expect=review())
    assert f.p.wait(3) == 0
    print("PASS private save failure and frozen writes")


def stopped(stack):
    f, d, launch = setup(stack)
    d.button("open_rack2")
    d.text("value", "-12")
    d.send("frame")
    assert "temporary" not in d.view["buttons"]
    d.send("enter")
    d.wait(lambda v: not v["pending"] and disk(f)["racks"][2]["plan"]["outputs"][0]["trim_db"] == -12)
    assert not any(w["pid"] for w in f.wait()["muted_workers"])
    f.edit("activate")
    f.settled(3)
    d.wait(lambda v: v["ports"] == 98)
    before = snapshot(f)
    d.button("source0")
    d.text("value", "-6")
    d.action("temporary")
    d.wait(lambda v: transient(v))
    d.button("back_graph")
    time.sleep(0.25)
    d.button("keep_target")
    assert transient(d.view)
    d.button("back_graph")
    time.sleep(0.25)
    d.button("discard_target")
    d.wait(lambda v: not v["workspace"] and not transient(v))
    assert snapshot(f) == before
    d.close()
    f.stop()
    print("PASS GUI stopped save, keep editing and disconnect on discard")


if __name__ == "__main__":
    for name in sys.argv[1:] or [
        "graphical",
        "concurrent",
        "leases",
        "stopped",
        "pressure",
        "feedback",
        "failure",
    ]:
        with ExitStack() as stack:
            globals()[name](stack)
