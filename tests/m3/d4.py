"""Headless Wayland and backpressure on the QA-only offline stream."""

import json, os, sys, signal, time
from contextlib import ExitStack
from pathlib import Path
from d2 import Editor, qa
from d3a import resize
from d3b import Fixture, change, matrix, output, worker, identity, it, disk, adjust
from d3c import edit, row, commit, a, b

it.OUT = Path("target/d4")
it.OUT.mkdir(exist_ok=True)


def setup(stack):
    f = Fixture(stack)
    f.env["SHOAL_OFFLINE_RACK"] = matrix
    it.CLI = f.base[0]
    f.service()
    d = Editor(
        lambda *args: f.start(*args, "--session", f.base[-1], "--attach"),
        qa.display(stack),
        f.env,
        f.socket,
    )
    d.button("rack_enable")
    d.wait(lambda v: v["patching"])
    f.edit("activate")
    s = f.settled(3)
    d.wait(lambda v: v["ports"] == 98)
    d.button("open_rack2")
    d.wait(lambda v: v.get("offline"))
    assert worker(s)["audio_applied"] is None
    return f, d, s


def frame(d, condition=lambda r: True):
    d.wait(lambda v: v.get("offline") and condition(v["offline"]["report"]))
    return d.view["offline"]["report"]


def graph(stack):
    f, d, s = setup(stack)
    r = frame(d)
    assert r["meters"]["outputs"][0]["peak"] == 0
    d.shot("muted")
    d.button("parameter1")
    d.button("switch")
    d.action("save_target")
    r = frame(d, lambda r: r["accepted"] == 1 and r["settled"][0] == 1)
    assert r["meters"]["outputs"][0]["peak"] > 0
    d.shot("tones")
    commit(f, edit(row(output, (a, 1), (b, -1), dry=a)))
    r = frame(d, lambda r: r["accepted"] == 2)
    assert r["applied"][0] == r["settled"][0] == 2
    before = disk(f)
    p = adjust(f, -15)
    frame(d, lambda r: r["accepted"] == 3)
    f.edit("rack-cancel", matrix)
    assert p.wait(3) == 0
    frame(d, lambda r: r["accepted"] == 4)
    assert before == disk(f)
    for mode in ["disconnected", "impulse", "silence", "invalid", "tones"]:
        f.edit("offline-test", mode)
        r = frame(d, lambda r: r["scene"] == mode)
        if mode == "disconnected":
            assert (
                r["meters"]["inputs"][0]["peak"] == 0
                and r["meters"]["inputs"][1]["peak"] > 0
            )
        if mode == "silence":
            assert all(
                x["peak"] == 0 and x["over_range"] for x in r["meters"]["inputs"]
            )
        if mode == "invalid":
            assert r["invalid_inputs"] > 0 and r["invalid_outputs"] == 0
        if mode != "tones":
            d.shot(mode)
    resize(d, 3840, 2160)
    for _ in range(2):
        d.send("larger")
        time.sleep(0.15)
    frame(d)
    d.shot("large")
    pid = f.call("offline")["pid"]
    assert pid in [
        int(k)
        for k in Path(f"/proc/{f.p.pid}/task/{f.p.pid}/children").read_text().split()
    ]
    os.kill(pid, signal.SIGSTOP)
    try:
        d.wait(lambda v: not v.get("offline"))
        d.shot("missing")
        f.edit("rack-stop", matrix, "--release")
        f.gone()
        f.edit("rack-restart", matrix)
        recovered = f.settled(3)
        d.wait(lambda v: v["ports"] == 98)
        assert not d.view.get("offline")
    finally:
        os.kill(pid, signal.SIGCONT)
    r = frame(d)
    assert r["generation"] == worker(recovered)["generation"] > worker(s)["generation"]
    assert d.view["offline"]["stale"] >= 1
    print(
        "PASS scalar, map, temporary, cancel, impulses, nonfinite, disconnected, old generation rejected",
        d.view["offline"]["stale"],
    )
    f.edit("offline-test", "trip")
    r = frame(d, lambda r: r["failed_blocks"] > 0)
    f.edit("offline-test", "tones")
    later = frame(d, lambda v: v["scene"] == "tones")
    assert later["failed_blocks"] > r["failed_blocks"] and later["meters"] is None
    d.shot("fault")
    f.edit("rack-stop", matrix, "--release")
    f.gone()
    f.edit("rack-restart", matrix)
    new = f.settled(3)
    r = frame(d, lambda r: r["generation"] == worker(new)["generation"])
    assert r["failed_blocks"] == 0 and r["meters"]
    d.shot("recovered")
    f.check(new)
    d.close()
    f.stop()
    print("PASS latched fault, explicit recovery and stable safety mute")


def stats(pid):
    line = Path(f"/proc/{pid}/stat").read_text().split()
    rss = next(
        l
        for l in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()
        if l.startswith("Rss:")
    )
    return (int(line[13]) + int(line[14])) / os.sysconf("SC_CLK_TCK"), int(
        rss.split()[1]
    ) / 1024


def pressure(stack):
    f, d, s = setup(stack)
    slow = f.start(*f.base, "offline-watch", "--json")
    first = json.loads(slow.stdout.readline())
    assert first["source"] == "offline"
    start = time.monotonic()
    pids = [f.p.pid, d.proc.pid, first["pid"]]
    samples = [[stats(p) for p in pids]]
    times = []
    rev = s["revision"]
    while time.monotonic() - start < 30:
        i = len(times)
        t = time.monotonic()
        f.edit("rack-commit", change(-(i % 18)))
        rev += 1
        frame(d, lambda r: r["accepted"] == i + 1)
        assert d.view["racks"]["revision"] == rev and d.view["patching"]
        times.append(time.monotonic() - t)
        samples.append([stats(p) for p in pids])
        time.sleep(0.08)
    total = time.monotonic() - start
    end = f.call("offline")
    assert end["dropped"] >= 1, end
    for label, series in zip(["manager", "GUI", "offline"], zip(*samples)):
        rss = [x[1] for x in series]
        print(
            label,
            "CPU % one core",
            round(100 * (series[-1][0] - series[0][0]) / total, 2),
            "RSS MiB first/peak/end",
            *[round(x, 2) for x in [rss[0], max(rss), rss[-1]]],
        )
    print(
        "control edits",
        len(times),
        "duration",
        round(total, 3),
        "max GUI confirmation ms",
        round(max(times) * 1000, 2),
        "dropped",
        end["dropped"],
        "skipped",
        end["skipped"],
        "ui skipped",
        d.view["offline"]["ui_skipped"],
    )
    assert max(times) < 1
    # Deliberately outrun the diagnostic cadence. Every durable edit must
    # remain observable even if only the latest plan is rendered.
    for i in range(24):
        result = f.edit("rack-commit", change(i + 1))
        rev += 1
        assert (
            result["revision"] == rev
            and disk(f)["racks"][2]["plan"]["outputs"][0]["trim_db"] == i + 1
        )
    d.wait(lambda v: v.get("offline") and v["offline"]["stamp"]["revision"] == rev)
    end = f.call("offline")
    print(
        "burst 24 durable commits, unsampled snapshots coalesced",
        end["coalesced"],
        "stale discarded",
        end["stale"],
        "renderer coalesced",
        end["report"]["coalesced"],
        "meter overwrites",
        end["report"]["overwritten"],
    )
    assert end["coalesced"] > 0
    latest = f.wait()
    assert identity(s) == identity(latest)
    f.check(latest)
    print(
        "limits",
        latest["limits"],
        "peak renderer queue/retire",
        end["report"]["queue_peak"],
        end["report"]["retired_peak"],
    )
    assert latest["limits"]["frame"] == 4194304
    f.edit("offline-test", "trip")
    f.edit("offline-test", "impulse")
    frame(d, lambda r: r["failed_blocks"] > 0)
    assert worker(f.wait())["safety_mute"]
    slow.terminate()
    d.button("back_graph")
    f.stop()
    d.wait(lambda v: "Disconnected" in v["phase"])
    f.service()
    f.edit("activate")
    current = f.settled(3)
    t = time.monotonic()
    d.send("retry")
    d.wait(
        lambda v: v.get("racks", {}).get("instance") == current["instance"]
        and v["ports"] == 98
    )
    full = time.monotonic() - t
    assert not d.view["patching"] and full < 5
    d.button("open_rack2")
    frame(d)
    meters = time.monotonic() - t
    assert not d.view["patching"] and meters < 1
    print(
        "PASS reattach view only, full and meter ms",
        round(full * 1000, 1),
        round(meters * 1000, 1),
    )
    d.close()
    f.stop()


if __name__ == "__main__":
    for name in sys.argv[1:] or ["graph", "pressure"]:
        with ExitStack() as stack:
            globals()[name](stack)
