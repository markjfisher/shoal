"""Bounded owner transport check. Ordinals come from cycle records, never PCM."""

from check import Preview, ExitStack, by
from studio import out, sides, buses
import json, os, sys, time, subprocess as sp
import gzip, struct, signal, runpy, shutil


def live(s):
    if "live_studio" in s:
        return s["service"] == "active" and all(
            w["render_permitted"] for w in s["muted_workers"]
        )
    return s["owner_preview"]["armed"]


def counter(path):
    with path.open("rb") as f:
        return struct.unpack("=IIQQQ", f.read(32))


def start(f, name, n, source, cap):
    p = f.start(
        out / "probe",
        str(f.server.pid),
        str(int(source)),
        "1024",
        str(n),
        str(cap),
        str(int(source)),
        name,
    )
    for _ in range(100):
        if name in [n["props"]["node.name"] for n in by(f.dump(), "Node").values()]:
            return p
        assert p.poll() is None
    raise AssertionError(name)


def wire(f):
    for i, ch in enumerate(sides):
        for bus in buses:
            f.link(bus + "_sink:monitor_" + ch, "master_sink:playback_" + ch)
        for pair in [
            ("capture:capture_AUX0", "mic_sink:input_" + ch),
            ("capture:capture_AUX0", "discord_mic_sink:input_" + ch),
            ("capture:capture_AUX" + str(i + 1), "games_sink:playback_" + ch),
            ("master_sink:monitor_" + ch, "master_gain_input:playback_" + ch),
            ("master_gain_output:monitor_" + ch, "app0:input_" + ch),
            ("discord_sink:monitor_" + ch, "app1:input_" + ch),
        ]:
            f.link(*pair)
        for bus in ["recorder_sink:playback_", "transcribe_sink:input_"]:
            for src in ["discord_mic_sink:capture_", "discord_sink:monitor_"]:
                f.link(src + ch, bus + ch)


def record(f, folder, control, blocks):
    cap = blocks + 512
    if control:
        wire(f)
    else:
        f.launch()
        f.stage()
    src = start(f, "source", 15, True, cap)
    rx = start(f, "receiver", 14, False, cap)
    for i in range(3):
        f.link("source:lane-" + str(i), "capture:input_AUX" + str(i))
    for i, bus in enumerate(buses):
        for j, ch in enumerate(sides):
            dest = "app2:input_" if i == 0 else bus + "_sink:playback_"
            f.link(f"source:lane-{3+2*i+j}", dest + ch)
            if i == 0:
                f.link("app2:monitor_" + ch, "games_sink:playback_" + ch)
    names = [
        "mic_sink:capture_",
        "discord_mic_sink:capture_",
        "recorder_sink:monitor_",
        "transcribe_sink:capture_",
        "app0:monitor_",
        "app1:monitor_",
        "games_sink:monitor_",
    ]
    for i, name in enumerate(names):
        for j, ch in enumerate(sides):
            f.link(name + ch, f"receiver:lane-{2*i+j}")
    nodes = {n["props"]["node.name"]: key for key, n in by(f.dump(), "Node").items()}

    def save(s=None):
        m = dict(
            nodes=nodes,
            server=f.cmd("D"),
            workers=s["muted_workers"] if s else [],
            xruns=f.lab.xruns(),
        )
        for key, p in [("source", src), ("receiver", rx)]:
            m[key] = counter(f.root / key)
            raw = (f.root / ("timings-" + str(p.pid))).read_bytes()
            m[key + "-trace"] = [v for v in struct.iter_unpack("=6Q6I", raw) if v[0]][
                : m[key][0]
            ]
            if blocks < 1000:
                with (f.root / key).open("rb") as a, gzip.open(
                    folder / (key + ".gz"), "wb"
                ) as b:
                    b.write(
                        a.read(
                            32 + m[key][0] * 1024 * 4 * (15 if key == "source" else 14)
                        )
                    )
            else:
                shutil.copyfile(f.root / key, folder / key)
        with gzip.open(folder / "events.gz", "wt") as fp:
            json.dump(m, fp)
        return m

    try:
        if not control:
            s = f.wait(lambda s: len(s["links"]) == 72)
            if not os.environ.get("SHOAL_INSTALLED_TEST"):
                f.edit("owner-arm")
            f.wait(
                lambda s: all(
                    w["render_permitted"]
                    and w["applied_sequence"] == w["requested_sequence"]
                    and not w["ramp"]
                    for w in s["muted_workers"]
                )
            )
        extra = [
            (f"source:lane-{5+i}", f"games_sink:playback_{ch}")
            for i, ch in enumerate(sides)
        ]
        if folder.name == "sum":
            for edge in extra:
                f.link(*edge)
            f.wait(lambda s: len(s["links"]) == 74 and live(s))
        os.kill(src.pid, signal.SIGUSR2)
        with (f.root / "source").open("rb") as fh:

            def read():
                fh.seek(-4, 2)
                return struct.unpack("I", fh.read(4))[0]

            deadline = time.monotonic() + 3
            while not (b := read()):
                assert time.monotonic() < deadline
                time.sleep(0.002)
        (folder / "start").write_text(str(b - 1))
        deadline = time.monotonic() + blocks * 1024 / 48000 + 30
        if folder.name in ("desktop", "move", "taps"):
            from desktop import moves

            moves(f, folder.name)
            assert counter(f.root / "source")[0] < b + blocks
        if blocks > 1000:
            exercise(f, folder)
        last = 0
        while counter(f.root / "source")[0] < b + blocks + 1:
            assert time.monotonic() < deadline
            if blocks > 1000 and time.monotonic() - last > 10:
                last = time.monotonic()
                s = f.call("status")
                print("blocks", counter(f.root / "source")[0] - b + 1, flush=True)
                assert live(s) and all(
                    w["render_permitted"] and not w["fault"] and not w["native"]["late"]
                    for w in s["muted_workers"]
                )
            time.sleep(0.04)
    finally:
        m = save(None if control else f.call("status", allow=(0, 1, 4)))
        print(
            m["source"],
            m["receiver"],
            "incomplete",
            sum(k == "I" for k, _, _ in m["server"]),
            m["xruns"],
        )
    if folder.name == "sum":
        for edge in extra:
            f.link("-d", *edge)
        s = f.wait(lambda s: len(s["links"]) == 72)
        assert all(w["render_permitted"] for w in s["muted_workers"])
    return m


def exercise(f, folder):
    main = f.doc["racks"][2]["plan"]
    changes = []

    def get(s):
        return s["muted_workers"][2]["native"]

    for key, value in [
        ("trim", -12),
        ("mute", True),
        ("mute", False),
        ("trim", main["outputs"][0]["trim_db"]),
    ]:
        old = get(f.wait())["applied"]
        arg = dict(
            address=dict(
                rack=main["id"], processor=main["outputs"][0]["port"]["id"], key=key
            ),
            values=[value],
        )
        f.edit("rack-commit", json.dumps(arg))
        w = get(f.wait(lambda s: get(s)["applied"] > old and not get(s)["ramping"]))
        changes.append([key, value, w["first"] + w["applied_at"]])
        (folder / "adjustments.json").write_text(json.dumps(changes))
    print("edits", changes)
    # Ordinary application on the existing games bus.
    for ch in sides:
        f.link("app3:monitor_" + ch, "games_sink:playback_" + ch)
    f.wait(lambda s: len(s["links"]) == 74 and live(s))
    for ch in sides:
        f.link("-d", "app3:monitor_" + ch, "games_sink:playback_" + ch)
    f.wait(lambda s: len(s["links"]) == 72 and live(s))
    print("application joined and left")
    with ExitStack() as stack:
        screen = runpy.run_path("tests/m1/check.py")["display"](stack)
        f.env.update(
            WAYLAND_DISPLAY=screen["WAYLAND_DISPLAY"], LIBGL_ALWAYS_SOFTWARE="1"
        )
        for i in range(2):
            gui = f.start(
                f.base[0],
                "--remote",
                f.socket,
                "--gui",
                "--session",
                "studio",
                "--attach",
            )
            end = time.monotonic() + 6
            while True:
                assert gui.poll() is None and time.monotonic() < end
                tree = sp.check_output(["swaymsg", "-t", "get_tree", "-r"], env=screen)
                if f'"pid":{gui.pid}'.encode() in tree.replace(b" ", b""):
                    break
                time.sleep(0.05)
            sp.run(["grim", folder / f"gui-{i}.png"], env=screen, check=True)
            gui.kill()
            assert gui.wait(2) == -signal.SIGKILL
            print("GUI window", gui.pid, "killed")
            assert live(f.wait())


if __name__ == "__main__":
    folder = out / sys.argv[1]
    folder.mkdir()
    with ExitStack() as stack:
        f = Preview(stack)
        m = record(
            f, folder, sys.argv[1] == "control", 28125 if sys.argv[1] == "soak" else 128
        )
        for key in ["source", "receiver"]:
            t = m[key + "-trace"]
            print(
                key,
                t[0],
                t[-1],
                {k for k, v in m["nodes"].items() if v in {e[6] for e in t}},
            )
