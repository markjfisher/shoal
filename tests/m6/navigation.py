"""The same synthetic input with and without attached clients."""

from studio import (
    Fixture,
    Editor,
    qa,
    launch,
    it,
    resize,
    bundle,
    ExitStack,
    json,
    time,
)
from signal_check import amp
import subprocess as sp
from pathlib import Path
from statistics import median


def check(stack):
    f = Fixture(stack)
    f.env["SHOAL_PLUGIN_CONFIG_HOME"] = str(f.root / "profile")
    f.session.unlink()
    f.run(f.base[0], "--import", it.OUT / "Voice.json", "studio")
    it.CLI = f.base[0]
    doc = f.session.read_bytes()
    c = json.loads(doc)["chains"][0]
    r = c["rack"]

    def window(edit=False):
        d = Editor(
            lambda *args: f.start(*args, "--session", f.base[-1], "--attach"),
            qa.display(stack),
            f.env,
            f.socket,
        )
        resize(d, 1920, 1080)
        if edit:
            d.button("rack_enable")
            d.wait(lambda v: v["patching"])
        d.button("open_rack0")
        return d

    launch(f)
    d = window(True)
    d.wait(lambda v: "plugin_recover" in v["buttons"])
    d.shot("missing")
    resize(d, 3840, 2160)
    d.shot("missing4k")
    resize(d, 1920, 1080)
    d.button("plugin_add")
    d.text("plugin_folder", str(bundle))
    d.action("add_lv2")
    d.wait(lambda v: not v["racks"]["studio"]["scanning"])
    d.button("plugin_add")
    d.action("plugin_recover")
    d.wait(lambda v: v.get("plugin_feedback"))
    start = f.wait()
    ident = start["studio"]["runners"][r]

    def usage():
        p = Path("/proc", str(ident["pid"]))
        return (
            time.monotonic(),
            sum(map(int, (p / "stat").read_text().split()[13:15])),
            (p / "status").read_text().split("VmHWM:")[1].splitlines()[0],
        )

    begin = usage()
    d.button("node3")
    d.send("frame")
    times = []
    for _ in range(50):
        for k in ["child_expand", "child_expand", "child_open", "parent_scope"]:
            at = time.monotonic()
            d.button(k)
            d.send("frame")
            times.append((time.monotonic() - at) * 1000)
    for k in ["tab_processors", "tab_mixer", "tab_graph"]:
        d.button(k)
    for key, x, y in [("pan", 500, 340), ("move", 580, 375), ("end", 580, 375)]:
        d.pointer(key, [x, y])
    d.send("frame")
    x, y = d.view["buttons"]["node2"]
    for key, pt in [("down", [x, y]), ("move", [x, y + 90]), ("up", [x, y + 90])]:
        d.pointer(key, pt)
    viewer = window()
    assert not viewer.view["patching"]
    viewer.close()
    d.close()
    time.sleep(10)
    d = window()
    d.wait(lambda v: v.get("plugin_feedback"))
    report = d.view["plugin_feedback"]
    end = usage()
    after = f.wait()
    assert after["studio"]["runners"][r] == ident
    assert start["routes"] == after["routes"] and after["submissions"] == 0
    assert doc == f.session.read_bytes() and report["sequence"] == 0
    d.close()
    f.stop()
    assert not f.audit()
    q = dict(
        plan=json.loads(doc)["racks"][0]["plan"],
        generation=ident["generation"],
        rate=48000,
        processors=c["processors"],
        network=c["network"],
        paths=[str(amp), str(bundle)],
    )
    with sp.Popen(
        [f.base[0].with_name("shoal-ladspa"), "render"], stdin=sp.PIPE, stdout=sp.PIPE
    ) as proc:
        for _ in range(report["frames"] // 4800):
            proc.stdin.write((json.dumps(q) + "\n").encode())
            proc.stdin.flush()
            ref = json.loads(proc.stdout.readline())
        proc.stdin.close()
    assert ref["frames"] == report["frames"] and ref["trace"] == report["trace"]
    import os

    print(
        "PASS",
        ident,
        "frames",
        ref["frames"],
        "trace",
        ref["trace"],
        "HWM",
        end[2],
        "CPU%",
        100 * (end[1] - begin[1]) / os.sysconf("SC_CLK_TCK") / (end[0] - begin[0]),
        "200 button roundtrips median/p95 ms",
        median(times),
        sorted(times)[189],
    )


if __name__ == "__main__":
    with ExitStack() as stack:
        check(stack)
