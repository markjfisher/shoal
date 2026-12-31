"""Independent mute and level readback for two playback streams on private PipeWire."""

from repatch import ExitStack, Repatch, REMOTE
import json
import socket
import time
import subprocess as sp

with ExitStack() as stack:
    f = Repatch(stack)
    for _ in range(2):
        f.start(
            "env",
            "-u",
            "PIPEWIRE_CONFIG_DIR",
            "pw-cat",
            "-R",
            REMOTE,
            "--target",
            "0",
            "-p",
            "--raw",
            "/dev/zero",
        )

    def streams():
        # Unlinked adapters can report missing optional timing parameters.
        result = sp.run(
            ["pw-dump", "-r", REMOTE, "-N"],
            env=f.env,
            timeout=4,
            capture_output=True,
            text=True,
            check=True,
        )
        for line in result.stderr.splitlines():
            assert "res:-2" in line and any(
                "ParamId:" + key + ") failed" in line
                for key in ("Latency", "Tag", "ProcessLatency")
            ), line
        return {
            n["id"]: n["info"]["params"]["Props"][0]
            for n in json.loads(result.stdout)
            if n["type"].endswith(":Node")
            and n["info"]["props"].get("media.class") == "Stream/Output/Audio"
            and n["info"]["props"].get("application.name") == "pw-cat"
        }

    f.wait(lambda _: len(streams()) == 2)
    a, b = streams()
    for n in (a, b):
        f.run(
            "pw-cli",
            "-r",
            REMOTE,
            "set-param",
            str(n),
            "PortConfig",
            "{ direction: Output, mode: dsp, format: { mediaType: audio, mediaSubtype: raw, format: F32P, rate: 48000, channels: 2, position: [ FL FR ] } }",
        )

        f.run(
            "pw-cli",
            "-r",
            REMOTE,
            "set-param",
            str(n),
            "Props",
            "{ channelVolumes: [ 1.0 1.0 ], channelMap: [ FL FR ] }",
        )

    def canvas():
        with socket.socket(socket.AF_UNIX) as sock:
            sock.settimeout(3)
            sock.connect(str(next((f.root / "shoal").glob("*.sock"))))
            request = dict(
                version=1,
                session="studio",
                remote=str(f.socket),
                op="canvas",
                release=False,
            )
            sock.sendall(json.dumps(request).encode() + b"\n")
            v = json.loads(sock.makefile("rb").readline())
            assert "expect" in v, str(v)[:350]
            return v["expect"], {x["token"]["id"]: x for x in v["volumes"]}

    def edit(node, action):
        # Wait for the transient pw-cli / pw-dump clients to leave the registry.
        time.sleep(0.2)
        ticket, levels = canvas()
        change = json.dumps(dict(before=levels[node], action=action))
        f.edit("node-volume", change, expect=ticket)
        for _ in range(60):
            r = f.call("result", ticket)
            if r["outcome"] != "pending":
                break
            time.sleep(0.05)
        assert r["outcome"] == "complete", (
            r["result"],
            streams()[node]["mute"],
            canvas()[1][node],
        )

    f.wait(lambda _: {a, b}.issubset(canvas()[1]))
    edit(a, {"Mute": True})
    assert streams()[a]["mute"] and not streams()[b]["mute"]
    edit(b, {"Mute": True})
    edit(a, {"Mute": False})
    assert not streams()[a]["mute"] and streams()[b]["mute"]
    f.run("pw-cli", "-r", REMOTE, "set-param", str(b), "Props", "{ mute: false }")
    f.wait(lambda _: not canvas()[1][b]["mute"])
    edit(a, {"Volume": dict(index=0, linked=True, percent=50)})
    assert streams()[a]["channelVolumes"] == [0.125, 0.125]
    assert streams()[b]["channelVolumes"] == [1, 1]
    f.stop()
    print("PASS independent playback streams, external unmute and linked volume")
