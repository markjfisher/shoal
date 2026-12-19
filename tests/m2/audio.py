"""Private deterministic continuity measurement."""

import os, select, time, subprocess as sp, json, sys
from contextlib import ExitStack
from sessions import f, SOURCE, it, Panel
from pathlib import Path

CLI = Path(os.getenv("SHOAL_AUDIO_CLI", "target/release/shoal")).resolve()


def run_test(stack, seconds):
    server, cmd, run, start, dump, root, env, _ = f.m0["fixture"](stack, audio=True)
    for pair in f.m0["PAIRS"]:
        run("pw-link", "-r", f.REMOTE, *pair)
    env.update(XDG_DATA_HOME=str(root / "data"))
    flags = sp.check_output(
        ["pkg-config", "--cflags", "--libs", "libpipewire-0.3"], text=True
    )
    sp.run(
        [
            "cc",
            "-O2",
            "-Wall",
            "-Werror",
            "tests/m2/tones.c",
            *flags.split(),
            "-lm",
            "-o",
            root / "tones",
        ],
        check=True,
    )
    tones = start(root / "tones")
    time.sleep(0.5)
    assert tones.poll() is None
    doc = json.loads(SOURCE.read_text())
    doc.update(
        bookmarks=[],
        nodes=[
            dict(
                key=k,
                selector=dict(virtual={"name": "test-" + k, "class": "Audio/" + kind}),
                position=None,
            )
            for k, kind in [("tones", "Source"), ("probe", "Sink")]
        ],
        routes=[],
    )
    for c in ["FL", "FR"]:

        def end(k):
            return dict(node=k, port=c, channel=c, media="audio")

        doc["routes"].append(
            dict(key=c, output=end("tones"), input=end("probe"), paused=None)
        )
    file = root / "test.json"
    file.write_text(json.dumps(doc))
    run(CLI, "--import", file, "test")
    socket = root / f.REMOTE
    base = [CLI, "--remote", socket, "--session", "test"]
    manager = start(*base, "serve")
    time.sleep(0.25)

    def call(*args):
        r = sp.run(
            [*base, *args, "--json"], env=env, text=True, capture_output=True, timeout=3
        )
        assert r.returncode == 0, r.stdout[:1200]
        return json.loads(r.stdout)

    s = call("status")
    print([r["state"] for r in s["routes"]])
    call("activate", "--expect", s["expect"])
    time.sleep(0.6)
    s = call("status")
    managed = [l for l in s["links"] if l["owned"]]
    print("managed", [(l["token"], l["serial"]) for l in managed])
    assert (
        len(s["links"]) == 18
        and len(managed) == 2
        and all(l["facts"]["state"] == "active" for l in managed)
    )

    def signal(c):
        tones.stdin.write(c)
        tones.stdin.flush()
        assert select.select([tones.stdout], [], [], 3)[0]
        return list(map(int, tones.stdout.readline().split()))

    screen = f.display(stack)
    it.CLI = CLI
    it.OUT = Path("target/m2-d")
    it.OUT.mkdir(exist_ok=True)

    def attach(*args):
        return start(*args, "--session", "test", "--attach")

    ids = {r["name"]: r["id"] for r in f.m0["normalize"](dump()) if r["type"] == "Node"}
    print(ids)
    expected = [
        len(s["nodes"]),
        sum(len(n["inputs"]) + len(n["outputs"]) for n in s["nodes"]),
        18,
    ]

    def arrange(d):
        d.send("fit")
        for name in ("app0", "games_sink", "recorder_sink"):
            pt = d.point(ids[name])
            d.pointer("add", pt)
            d.pointer("unadd", pt)
        assert len(d.view["selected"]) == 3
        d.pointer("right", (18, 95))
        d.pointer("release", (18, 95))
        d.button("Top")
        d.send("frame")
        assert len({d.view["positions"][str(k)][1] for k in d.view["selected"]}) == 1
        d.send("escape")
        d.send("fit")
        d.button("views")
        d.button("bookmark_name")
        d.send("text Microphone fan-out")
        d.button("bookmark")
        d.button("session_close")
        d.send("save")
        d.send("frame")
        assert not d.view["session"]["dirty"], d.view["session"]
        return d.view["camera"]

    def cpu(p):
        fields = Path(f"/proc/{p.pid}/stat").read_text().split()
        return sum(map(int, fields[13:15])) / os.sysconf("SC_CLK_TCK")

    def rss(p):
        return int(
            next(
                l
                for l in Path(f"/proc/{p.pid}/status").read_text().splitlines()
                if l.startswith("VmRSS:")
            ).split()[1]
        )

    def measure(stress):
        cmd("a")
        x = cmd("x")[0][1]
        signal(b"s")
        t = time.monotonic()
        base_cpu = cpu(manager)
        if stress:
            for i in range(7):
                d = Panel(attach, screen, env, socket, expected=expected)
                gui = d.proc
                ready = time.monotonic()
                assert not d.view["patching"] and set(d.view["owned"]) == {
                    l["token"]["id"] for l in managed
                }
                if i == 0:
                    camera = arrange(d)
                else:
                    d.send("actual")
                    d.button("views")
                    d.button("recall0")
                    d.send("frame")
                    assert all(
                        abs(a - b) < 0.01 for a, b in zip(camera, d.view["camera"])
                    ), (camera, d.view["camera"])
                    if i == 2:
                        d.capture("audio-recall")
                    d.send("escape")
                    d.button("routes")
                    d.send("frame")
                    if i == 2:
                        d.capture("audio-routes")
                time.sleep(min(3, seconds / 14))
                print(
                    i,
                    "attached at",
                    round(ready - t, 3),
                    "GUI CPU seconds",
                    cpu(gui),
                    "RSS kB",
                    rss(gui),
                )
                if i % 2:
                    gui.kill()
                else:
                    sp.run(
                        ["swaymsg", "kill"], env=screen, check=True, stdout=sp.DEVNULL
                    )
                assert gui.wait(3) == (-9 if i % 2 else 0)
                assert call("status")["links"] == s["links"]
                time.sleep(min(4, seconds / 18))
        time.sleep(max(0, t + seconds + 0.1 - time.monotonic()))
        stats = signal(b"e")
        events = [e for e in cmd("a") if e[2] != "Client"]
        elapsed = time.monotonic() - t
        xruns = cmd("x")[0][1] - x
        print(
            "churn" if stress else "control",
            stats,
            "xruns",
            xruns,
            events,
            "elapsed",
            round(elapsed, 3),
            "service CPU %",
            round(100 * (cpu(manager) - base_cpu) / elapsed, 3),
            "RSS kB",
            rss(manager),
        )
        rate, quantum, blocks, samples, gaps, left, right = stats
        assert not events and not any([xruns, gaps, left, right])
        assert (
            rate == 48000 and samples == blocks * quantum and samples >= seconds * rate
        )
        assert abs(samples / rate - elapsed) < 0.1
        assert call("status")["links"] == s["links"]

    measure(False)
    measure(True)
    call("stop", "--expect", call("status")["expect"])
    manager.wait(2)


if __name__ == "__main__":
    with ExitStack() as stack:
        run_test(stack, float(sys.argv[1]) if len(sys.argv) > 1 else 60)
