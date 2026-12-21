"""One synthetic plugin and one isolated rack. No other active routes."""

import matrix as a
from matrix import live, Path, ExitStack, json, time, subprocess, ticks, read
import hashlib, tempfile, sys, math
from array import array


def setup(stack, n, kind):
    path = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="shoal-fault-")))
    module = path / "fault.so"
    subprocess.run(
        [
            "cc",
            "-Wall",
            "-Werror",
            "-fPIC",
            "-shared",
            f"-DFAULT={kind}",
            "tests/d5/steady/fault.c",
            "-o",
            module,
        ],
        check=True,
    )
    a.widths[:] = [1]
    doc = a.document()
    p = doc["racks"][0]["plan"]
    ports = json.loads(Path("target/d5/voice.json").read_text())["chains"][0][
        "processors"
    ][0]["plugin"]["ports"][1:]
    plugin = dict(
        format="LADSPA",
        uid=654321,
        label="private_probe",
        name="Private",
        maker="Test",
        ports=ports,
        sha256=hashlib.sha256(module.read_bytes()).hexdigest(),
    )
    lane = [p["inputs"][0]["port"]["id"]]
    proc = dict(id=a.uid(), plugin=plugin, inputs=lane, outputs=lane, controls={})
    doc["chains"] = [dict(rack=p["id"], processors=[proc])]
    return live.Live(
        stack,
        n,
        False,
        initial_256=n == 256,
        audit_cycles=True,
        document=doc,
        test_plugins=path,
    )


def test(stack, n, kind, m):
    f = setup(stack, n, kind)
    old = live.worker(f.status, f.id)
    gen = f.probe("generator", True, seconds=8)
    sink = f.probe("line", seconds=8)
    f.link("generator:lane-0", f.pin("inputs"))
    f.link(f.pin("outputs"), "line:lane-0")
    if kind:
        s = f.wait(lambda s: live.worker(s, f.id)["state"] == "quarantined", timeout=5)
    else:
        s = f.wait(lambda s: live.worker(s, f.id)["native"]["samples"] >= 48000)
    at = time.monotonic_ns()
    m["worker"] = w = live.worker(s, f.id)
    m["links"] = f.lab.links()
    m["xruns"] = f.lab.xruns()
    m["events"] = events = f.cmd("D")
    m["traces"] = rows = {
        k: read(f.root / f"timings-{pid}")
        for k, pid in dict(generator=gen.pid, line=sink.pid, rack=old["pid"]).items()
    }
    assert len(rows["rack"]) > 24576 // n
    m["ms"] = (at - rows["rack"][24576 // n]["ns"]) / 1e6

    def samples(key):
        count, bad, *_ = ticks(f.root / key)
        assert count and not bad
        data = array("f")
        with (f.root / key).open("rb") as file:
            file.seek(32)
            data.fromfile(file, n * count)
        return data

    src = samples("generator")
    output = samples("line")
    assert src[24576] == 0.625 + 6 / 32768
    on = [int(t) for k, d, t in events if k == "A"]
    driver = rows["generator"][0]["driver"]
    starts = [int(t) for k, d, t in events if d == driver and k == "S"]
    assert len(on) == 2 and starts[0] >= on[0]
    origin = sum(t < on[1] for t in starts)
    m["origin"] = origin
    assert rows["line"][0]["position"] == rows["generator"][origin]["position"]
    length = (24576 if kind else 48000) - origin * n
    assert 0 < length <= len(output)
    wrong = 0
    for i, v in enumerate(output):
        j = i + origin * n
        expect = 0 if kind and j >= 24576 else -0.5 * src[j] * min(1, (j + 1) / 240)
        if not abs(v - expect) <= 1e-5:
            m.setdefault("first", [i, v, expect])
            wrong += 1
    m.update(wrong=wrong, checked=len(output))
    if kind:
        assert not m["links"] and not Path(f"/proc/{old['pid']}").exists()
        assert w["restart_required"] and not w["render_permitted"] and m["ms"] <= 2000
        f.edit("rack-restart", f.id)
        r = live.worker(f.wait(lambda s: live.worker(s, f.id).get("native")), f.id)
        m["restart"] = [old["generation"], r["generation"], r["native"]["samples"]]
        assert (
            r["generation"] > old["generation"]
            and r["pid"] != old["pid"]
            and not f.lab.links()
            and not r["native"]["samples"]
        )
    else:
        assert (
            not w["fault"]
            and not any(k == "I" for k, _, _ in events)
            and not any(m["xruns"].values())
        )
    f.stop()
    assert not wrong


if __name__ == "__main__":
    n, kind = map(int, sys.argv[1:])
    assert n in (256, 1024) and kind in range(4)
    m = {}
    with (a.out / f"plugin-{n}-{kind}.json").open("x") as log:
        try:
            with ExitStack() as stack:
                test(stack, n, kind, m)
            m["pass"] = True
        finally:
            json.dump(m, log)
            print(
                n,
                kind,
                m.get("ms"),
                m.get("wrong"),
                m.get("restart"),
                m.get("worker", {}).get("fault"),
            )
