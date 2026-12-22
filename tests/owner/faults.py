"""One deliberate fault per private fixture. Independent downstream PCM."""

from signal_check import start, counter
from check import Preview, ExitStack
from pathlib import Path
import sys, json, os, struct, time, hashlib, signal, gzip, subprocess as sp
from studio import uid, out


def setup(f, kind):
    path = f.root / "plugins"
    path.mkdir()
    f.env["LADSPA_PATH"] = path
    lib = path / "probe.so"
    sp.run(
        [
            "cc",
            "-shared",
            "-fPIC",
            "-Wall",
            "-Werror",
            f"-DINJECT={kind}",
            "tests/owner/fault.c",
            "-o",
            lib,
        ],
        check=True,
    )
    plugin = json.loads(
        sp.check_output(
            [
                f.base[0].with_name("shoal-ladspa"),
                "probe",
                lib,
                hashlib.sha256(lib.read_bytes()).hexdigest(),
            ]
        )
    )[0]
    d = f.doc
    d["routes"] = []
    d["racks"] = d["racks"][:2]
    d["nodes"] = [
        n
        for n in d["nodes"]
        if n["key"] in ("capture", "app0", "app1", uid("Voice"), uid("Line"))
    ]
    for i, r in enumerate(d["racks"]):
        p = r["plan"]
        a, b = p["inputs"][0], p["outputs"][0]
        p.update(inputs=[a], outputs=[b])
        b["trim_db"] = 0
        b["sends"][0]["coefficient"] = 0.5

        def port(x):
            return dict(
                node=p["id"],
                port="port-" + x["port"]["id"].replace("-", ""),
                media="audio",
                channel=x["port"]["channel"],
            )

        ch = f"AUX{i+1}"
        cap = dict(node="capture", port="capture_" + ch, channel=ch, media="audio")
        app = dict(node=f"app{i}", port="input_FL", channel="FL", media="audio")
        for x, y in [(cap, port(a)), (port(b), app)]:
            d["routes"].append(
                dict(key=f'leg-{len(d["routes"])}', output=x, input=y, paused=None)
            )
    d["chains"] = d["chains"][:1]
    # Both Voice profiles reduce to one synthetic test processor here.
    d["chains"][0]["processors"] = d["chains"][0]["processors"][:1]
    d["chains"][0]["processors"][0].update(plugin=plugin, controls={})
    f.session.write_text(json.dumps(d))


def trial(f, kind, folder):
    setup(f, kind)
    f.launch()
    f.stage()
    probes = {"source": start(f, "source", 3, True, 512)}
    for i, k in enumerate(["target", "healthy"]):
        # A disconnected target monitor can become its own driver.
        # Preserve all its blocks and validate via actual driver intervals.
        if k == "target":
            f.env["SHOAL_D5_IDENTITY"] = "receiver"
        probes[k] = start(f, k, 1, False, 512)
        f.env.pop("SHOAL_D5_IDENTITY", None)
        f.link(f"app{i}:monitor_FL", k + ":lane-0")
        f.link(f"source:lane-{i+1}", f"capture:input_AUX{i+1}")
    f.wait(lambda s: len(s["links"]) == 10)

    def ready(s):
        return all(
            w["render_permitted"]
            and w["applied_sequence"] == w["requested_sequence"]
            and not w["ramp"]
            for w in s["muted_workers"]
        )

    if "live_studio" not in f.wait():
        f.edit("owner-arm")
    old = f.wait(ready)
    victim, peer = old["muted_workers"]
    m = dict(before=old, kind=kind)

    def waitfor(count):
        end = time.monotonic() + 1
        while counter(f.root / "source")[0] < count:
            assert time.monotonic() < end
            time.sleep(0.002)

    try:
        os.kill(probes["source"].pid, signal.SIGUSR2)
        deadline = time.monotonic() + 1
        with (f.root / "source").open("rb") as fh:
            while True:
                fh.seek(-4, 2)
                b = struct.unpack("I", fh.read(4))[0] - 1
                if b >= 0:
                    break
                assert time.monotonic() < deadline
        m["b"] = b
        if kind:
            incident = f.wait(
                lambda s: s["muted_workers"][0]["state"] == "quarantined", timeout=6
            )
            m.update(detected=time.monotonic_ns(), incident=incident)
            print(
                "incident",
                [(w["state"], w["fault"]) for w in incident["muted_workers"]],
            )
            assert (
                incident["muted_workers"][1]["pid"] == peer["pid"]
                and not Path(f"/proc/{victim['pid']}").exists()
            )
            waitfor(counter(f.root / "source")[0] + 5)
            m["detached"] = f.wait()
            assert len(m["detached"]["links"]) == 8
            m["restart"] = time.monotonic_ns()
            if "live_studio" in old:
                f.edit("rack-restart", victim["id"], expect=old["expect"], allow=(3,))
                m["rearm"] = time.monotonic_ns()
            f.edit("rack-restart", victim["id"])
            stage = f.wait(
                lambda s: all(
                    r["state"] == "satisfied" and r["links"][0]["state"] == "active"
                    for r in s["routes"]
                ),
                timeout=5,
            )
            m["replacement"] = stage
            if "live_studio" in old:
                assert stage["muted_workers"][0]["pid"] != victim["pid"]
                assert all(r["links"][0]["owner"] == "service" for r in stage["routes"])
            else:
                assert (
                    stage["muted_workers"][0]["safety_mute"]
                    and stage["muted_workers"][0]["pid"] != victim["pid"]
                )
                print("replacement inhibited", stage["owner_preview"])
                assert all(r["links"][0]["owner"] == "service" for r in stage["routes"])
                f.edit("owner-arm", expect=old["expect"], allow=(3,))
                assert not f.wait()["muted_workers"][0]["render_permitted"]
                m["rearm"] = time.monotonic_ns()
                f.edit("owner-arm")
            m["new"] = f.wait(ready)
            waitfor(counter(f.root / "source")[0] + 10)
        else:
            waitfor(b + 40)
        m["after"] = f.wait()
    finally:
        m["server"] = f.cmd("D")
        m["xruns"] = f.lab.xruns()
        m["status"] = f.call("status", allow=(0, 1, 4))
        raw = (f.root / f"{f.server.pid}.node").read_bytes()
        m["edges"] = [e for e in struct.iter_unpack("=8Q", raw) if e[0]]
        for k, p in probes.items():
            count = counter(f.root / k)
            m[k] = count
            raw = (f.root / ("timings-" + str(p.pid))).read_bytes()
            m[k + "-trace"] = [v for v in struct.iter_unpack("=6Q6I", raw) if v[0]][
                : count[0]
            ]
            with gzip.open(folder / (k + ".gz"), "wb") as fp:
                fp.write((f.root / k).read_bytes())
        with gzip.open(folder / "events.gz", "wt") as fp:
            json.dump(m, fp)


if __name__ == "__main__":
    kind = int(sys.argv[1])
    folder = out / sys.argv[2]
    folder.mkdir()
    with ExitStack() as stack:
        f = Preview(stack, Path("target/d5/edges/build").resolve())
        trial(f, kind, folder)
