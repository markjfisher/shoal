"""Private server only. Exercise the staged worker with a local Surge XT install."""

from repatch import ExitStack, Repatch, REMOTE, studio, deepcopy
import uuid, sys, subprocess, hashlib, json, os, tempfile, time
from pathlib import Path

# --editor runs the same live test on an isolated display using Pillow and libXtst.
display = None
if sys.argv[1:] in (["--editor"], ["--live-patch"]):
    os.execvp(
        "bwrap",
        [
            "bwrap",
            "--die-with-parent",
            "--unshare-net",
            "--ro-bind",
            "/",
            "/",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--unsetenv",
            "DISPLAY",
            "--unsetenv",
            "WAYLAND_DISPLAY",
            "--unsetenv",
            "XAUTHORITY",
            "--setenv",
            "HOME",
            "/tmp",
            "--setenv",
            "XDG_RUNTIME_DIR",
            "/tmp",
            "xvfb-run",
            "--server-num=99",
            "--auto-servernum",
            "-s",
            "-screen 0 2560x1440x24",
            sys.executable,
            "-B",
            __file__,
            "--private-display",
            str(os.stat("/proc/self/ns/net").st_ino),
            sys.argv[1],
        ],
    )
if sys.argv[1:2] == ["--private-display"]:
    assert os.stat("/proc/self/ns/net").st_ino != int(sys.argv[2])
    import ctypes
    from PIL import ImageGrab

    display = {k: os.environ[k] for k in ("DISPLAY", "XAUTHORITY")}
    assert int(display["DISPLAY"].removeprefix(":")) >= 99
    if sys.argv[3:] == ["--live-patch"]:
        display["SHOAL_LIVE_PATCH"] = "1"
    # Provide the window manager atoms JUCE expects on a bare X server.
    x = ctypes.CDLL("libX11.so.6")
    x.XOpenDisplay.restype = ctypes.c_void_p
    connection = ctypes.c_void_p(x.XOpenDisplay(None))
    assert connection.value
    for atom in (
        "_NET_WM_PID _NET_WM_NAME _NET_WM_ICON_NAME _NET_WM_WINDOW_TYPE "
        "_NET_WM_WINDOW_TYPE_NORMAL _NET_WM_STATE _NET_WM_ICON UTF8_STRING "
        "WM_PROTOCOLS WM_DELETE_WINDOW _XEMBED _XEMBED_INFO"
    ).split():
        x.XInternAtom(connection, atom.encode(), 0)
    x.XSync(connection, 0)

bundle = Path("/usr/lib/vst3/Surge XT.vst3")
h = hashlib.sha256()
for p in sorted(bundle.rglob("*")):
    if p.is_file():
        h.update(
            str(p.relative_to(bundle)).encode()
            + b"\0"
            + hashlib.sha256(p.read_bytes()).hexdigest().encode()
        )
with tempfile.TemporaryDirectory() as home:
    (plugin,) = json.loads(
        subprocess.check_output(
            ["target/studio-kit/shoal-ladspa", "probe", bundle, h.hexdigest()],
            env={"HOME": home, "PATH": os.environ["PATH"]},
        )
    )
assert plugin["lv2"]["midi"]


def setup(doc, plan):
    rid = plan["id"]
    plan.update(deepcopy(studio["racks"][1]["plan"]))
    plan["id"] = rid
    for o in plan["outputs"]:
        o["mute"] = False
    mid = "d1000000-0000-4000-8000-000000000012"
    plan["midi"] = dict(
        input=dict(id=mid, label="MIDI In", channel=None),
        output=None,
        instrument=True,
        listen=1,
        send=2,
        transpose=12,
    )
    pid = "d1000000-0000-4000-8000-000000000017"
    ports = [i["port"] for i in plan["inputs"]]
    proc = dict(
        id=pid,
        plugin=plugin,
        inputs=[],
        outputs=[],
        controls={
            pin["key"]: p["default"]
            for pin, p in zip(plugin["lv2"]["pins"], plugin["ports"])
            if p["input"] and not p["audio"]
        },
    )
    graph = dict(
        id=rid,
        inputs=ports,
        outputs=ports,
        nodes=[dict(id=pid, name="Surge XT", kind="plugin")],
        cables=[{"from": [pid, i], "to": [rid, i], "weight": 1} for i in range(2)],
    )
    global chain
    chain = dict(rack=rid, processors=[proc], network=graph)
    doc.update(
        schema=6,
        chains=[
            dict(rack=rid, processors=[], network=dict(graph, nodes=[], cables=[]))
        ],
    )
    doc["nodes"].append(
        dict(
            key="player",
            position=None,
            selector=dict(
                application=dict(
                    id="org.shoal.miditest",
                    stream="EventSource",
                    **{"class": "Stream/Output/Midi"},
                )
            ),
        )
    )
    doc["routes"] = [
        dict(
            key="keys",
            paused=None,
            output=dict(node="player", port="output_1", media="midi", channel=None),
            input=dict(
                node=rid,
                port="port-" + mid.replace("-", ""),
                channel=None,
                media="midi",
            ),
        )
    ]


with ExitStack() as stack:
    f = Repatch(stack, setup, vst3=bundle.parent, display=display)
    import socket

    f.wait(
        lambda s: (
            s["muted_workers"][0]["native"].get("received")
            if s["muted_workers"][0]["native"]
            else False
        )
    )

    # Use the same framed edit as the GUI. Large descriptors exceed a shell argument.
    def publish(argument, *, stale=False):
        req = dict(
            version=1,
            session="studio",
            remote=str(f.socket),
            op="rack-plugin",
            edit=True,
            release=False,
            expect=f.call("rack-preview")["expect"],
            argument=json.dumps(argument),
        )
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
            sock.settimeout(6)
            sock.connect(
                str(next((Path(f.env["XDG_RUNTIME_DIR"]) / "shoal").glob("*.sock")))
            )
            sock.sendall(json.dumps(req).encode() + b"\n")
            reply = json.loads(sock.makefile("rb").readline())
            if stale:
                reason = "Live patch changed" if "live_patch" in argument else "Recovery selection changed"
                assert reply["code"] != 0 and reason in reply["message"], reply.get("message")
            else:
                assert reply["code"] == 0, str(reply)[:500]

    publish(dict(modular=dict(chain=chain, unity=False)))
    saved_doc = json.loads(f.session.read_bytes())
    saved_chain = saved_doc["chains"][0]
    assert saved_chain["processors"][0]["state"]
    # Use separate disposable helpers. No private snapshot data in assertions.
    job = dict(
        plan=saved_doc["racks"][0]["plan"],
        network=saved_chain["network"],
        processors=saved_chain["processors"],
        paths=[str(bundle)],
        rate=48000,
        generation=1,
    )

    def verify(candidate, full=False):
        env = dict(f.env, SHOAL_PATCH_TIMINGS="1")
        env.pop("SHOAL_FULL_VST3_PROBE", None)
        if full:
            env["SHOAL_FULL_VST3_PROBE"] = "1"
        result = subprocess.run(
            ["target/studio-kit/shoal-ladspa", "verify-editor"],
            input=json.dumps(candidate).encode() + b"\n",
            env=env,
            capture_output=True,
            timeout=6,
        )
        return json.loads(result.stdout), result.stderr

    for full in (False, True):
        reply, trace = verify(job, full)
        assert reply == {"states": {}}
        assert f"probe_view={int(full)} ".encode() in trace
        assert b"shoal patch render " in trace
    for field in ("sha256", "maker"):
        changed = deepcopy(job)
        changed["processors"][0]["plugin"][field] = "0" * 64
        reply, trace = verify(changed)
        assert "error" in reply and b"shoal patch render " not in trace
    print(
        "PASS fresh Surge verification, full probe fallback and changed build/signature rejection"
    )
    path = f.root / "note.mid"
    path.write_bytes(
        bytes.fromhex(
            "4d546864 00000006 0000 0001 0060 4d54726b 0000000e 8140903060 8300803000 "
            + ("8300ff2f00" if display else "a000ff2f00")
        )
    )
    probe = f.root / "probe"
    f.run(
        "cc",
        "tests/d5/probe.c",
        "-o",
        probe,
        *f.run("pkg-config", "--cflags", "--libs", "libpipewire-0.3").split(),
    )
    f.start(probe, str(f.server.pid), "0", "1024", "1", "5000", "0", "receiver")
    time.sleep(0.2)
    pin = next(
        x.strip()
        for x in f.run("pw-link", "-r", REMOTE, "-o").splitlines()
        if f.rack in x
    )
    f.run("pw-link", "-r", REMOTE, pin, "receiver:lane-0")
    player = f.start(
        "pw-midiplay",
        "-R",
        REMOTE,
        "--target",
        "0",
        "-P",
        "{ application.id = org.shoal.miditest media.name = EventSource }",
        path,
    )
    levels = []
    for i in range(13):
        time.sleep(0.32)
        s = f.wait()
        w = s["muted_workers"][0]
        assert w["pid"] == f.pid and w["state"] == "bound"
        levels.append(min(o["peak"] for o in w["native"]["meters"]["outputs"]))
    assert levels[0] == 0 and max(levels) > 0.001 and levels[-1] < 0.0001, levels
    print("PASS Surge XT stereo and note release", max(levels))
    if not display:
        # Keep the player alive past note release. Both the managed MIDI
        # route and the external audio link must survive on the same ports.
        def links():
            return f.run("pw-link", "-r", REMOTE, "-l")

        original = links()
        assert "pw-midiplay:output_1" in original and "receiver:lane-0" in original
        saved = json.loads(f.session.read_bytes())["chains"][0]
        empty = dict(rack=f.rack, processors=[], network=dict(saved["network"], nodes=[], cables=[]))
        for next_chain in (empty, saved):
            previous = f.wait()["muted_workers"][0]["native"]["received"]
            publish(dict(modular=dict(chain=next_chain, unity=False)))
            for _ in range(40):
                time.sleep(0.05)
                worker = f.wait()["muted_workers"][0]
                assert worker["pid"] == f.pid and worker["state"] == "bound"
                assert original == links()
                if worker["native"]["applied"] > previous:
                    if not next_chain["processors"] and any(o["peak"] for o in worker["native"]["meters"]["outputs"]):
                        continue  # Wait for a meter window fully after the swap.
                    break
            else:
                raise AssertionError("Instrument graph was not applied")
            if not next_chain["processors"]:
                assert all(o["peak"] == 0 for o in worker["native"]["meters"]["outputs"])
        print("PASS silent empty rack and instrument replacement with unchanged MIDI and audio links")

        # Publish the same internal lanes, keeping the instrument, its saved
        # patch and the managed MIDI endpoint through the worker replacement.
        before = json.loads(f.session.read_bytes())
        definition = deepcopy(before["racks"][0])
        plan = definition["plan"]
        plan["midi"]["instrument"] = False
        plan["returns"] = deepcopy(plan["inputs"])
        for raw, wet, out in zip(plan["inputs"], plan["returns"], plan["outputs"]):
            raw["gain_db"] = 0
            wet["port"]["id"] = str(uuid.UUID(int=uuid.UUID(raw["port"]["id"]).int ^ (1 << 127)))
            out["sends"][0]["source"] = wet["port"]["id"]
        f.edit("rack-edit", json.dumps(definition), "--release")
        worker = f.wait(
            lambda s: s["muted_workers"][0]["state"] == "bound"
            and s["muted_workers"][0]["pid"] != f.pid
            and (s["muted_workers"][0]["native"] or {}).get("received")
        )["muted_workers"][0]
        f.pid = worker["pid"]
        after = json.loads(f.session.read_bytes())
        assert after["schema"] == 8 and after["routes"] == before["routes"]
        assert after["chains"][0]["processors"] == before["chains"][0]["processors"]
        assert after["racks"][0] == definition
        inputs = [line for line in f.run("pw-link", "-r", REMOTE, "-i").splitlines()
                  if f.rack in line]
        assert len(inputs) == 3, inputs
        wired = deepcopy(after["chains"][0])
        audio = [p for p in plugin["ports"] if p["input"] and p["audio"]]
        assert len(audio) >= 2
        for i in range(2):
            wired["network"]["cables"].append(
                {"from": [f.rack, i], "to": [wired["processors"][0]["id"], i], "weight": 1}
            )
        previous = worker["native"]["received"]
        publish(dict(modular=dict(chain=wired, unity=False)))
        f.start(probe, str(f.server.pid), "1", "1024", "2", "1500", "0", "tone")
        f.wait(lambda _: "tone:lane-1" in f.run("pw-link", "-r", REMOTE, "-o"))
        for i, inlet in enumerate(definition["plan"]["inputs"]):
            port = "port-" + inlet["port"]["id"].replace("-", "")
            target = next(line.strip() for line in inputs if port in line)
            f.run("pw-link", "-r", REMOTE, f"tone:lane-{i}", target)
        f.run("pw-link", "-r", REMOTE, pin, "receiver:lane-0")
        f.wait(lambda s: s["muted_workers"][0]["native"]["applied"] > previous)
        assert "pw-midiplay:output_1" in links()

        assert json.loads(f.session.read_bytes())["chains"][0]["network"] == wired["network"]
        print("PASS published stereo inputs and routed both to Surge XT alongside MIDI")
        publish(dict(modular=dict(chain=after["chains"][0], unity=False)))
        plan["inputs"] = []
        refusal = f.edit("rack-edit", json.dumps(definition), "--release", allow=(1, 2, 3, 4))
        assert "Disconnect" in json.dumps(refusal), refusal
        assert f.wait()["muted_workers"][0]["pid"] == f.pid
        for i, inlet in enumerate(after["racks"][0]["plan"]["inputs"]):
            port = "port-" + inlet["port"]["id"].replace("-", "")
            target = next(line.strip() for line in inputs if port in line)
            f.run("pw-link", "-r", REMOTE, "-d", f"tone:lane-{i}", target)
        time.sleep(.12)
        f.edit("rack-edit", json.dumps(definition), "--release")
        worker = f.wait(lambda s: s["muted_workers"][0]["state"] == "bound"
                        and s["muted_workers"][0]["pid"] != f.pid
                        and (s["muted_workers"][0]["native"] or {}).get("received"))["muted_workers"][0]
        f.pid = worker["pid"]
        restored = json.loads(f.session.read_bytes())
        assert restored["racks"][0] == definition and restored["routes"] == before["routes"]
        assert restored["chains"][0]["processors"] == before["chains"][0]["processors"]
        assert not restored["chains"][0]["network"]["inputs"]
        assert "pw-midiplay:output_1" in links()
        print("PASS explicit zero inputs after sidechain removal")

    def restart():
        f.p = f.start(*f.base, "serve-live", str(f.server.pid),
                      hashlib.sha256(f.session.read_bytes()).hexdigest())
        f.wait(lambda s: not s["studio"]["scanning"], timeout=15)
        f.edit("activate")
        f.pid = f.wait(lambda s: s["muted_workers"][0]["state"] == "bound")["muted_workers"][0]["pid"]

    if not display:
        player.terminate()
        player.wait(timeout=5)
        time.sleep(.2)
        f.stop()
        restart()
        f.run("pw-link", "-r", REMOTE, pin, "receiver:lane-0")
        f.start(*player.args)
        def sounding(s):
            w = s["muted_workers"][0]
            return w["pid"] == f.pid and w["native"] and w["native"]["meters"] and min(
                (o["peak"] for o in w["native"]["meters"]["outputs"]), default=0
            ) > 0.001
        f.wait(sounding, timeout=6)
        print("PASS post-migration restart, saved MIDI route and stereo audio")
    if display:
        # Wait for the transient MIDI player to disconnect before a reviewed save.
        player.wait(timeout=8)
        # Optional deterministic audio check on the stock XT 1.3.4 Templates
        # bank. The rack transposes MIDI 48 up one octave to middle C.
        wave = os.getenv("SHOAL_TEST_WAVE")
        if wave:
            assert wave in ("saw", "sine", "square")
            notes = bytes.fromhex("00903060 40803000") * 300 + bytes.fromhex("00ff2f00")
            path.write_bytes(bytes.fromhex("4d546864 00000006 0000 0001 0060 4d54726b")
                             + len(notes).to_bytes(4, "big") + notes)
            f.start(*player.args)

        def spectrum(name, expected):
            import cmath, math, statistics, struct

            if name != "receiver":
                f.start(probe, str(f.server.pid), "0", "1024", "1", "500", "0", name)
                for _ in range(100):
                    if name + ":lane-0" in f.run("pw-link", "-r", REMOTE, "-i"):
                        break
                    time.sleep(0.05)
                output = next(line.strip() for line in f.run("pw-link", "-r", REMOTE, "-o").splitlines()
                              if f.rack in line)
                f.run("pw-link", "-r", REMOTE, output, name + ":lane-0")

            # Collect fresh blocks only. Allow time for the managed MIDI
            # route and note onset, then score ten Hann-windowed segments.
            with (Path(f.env["XDG_RUNTIME_DIR"]) / name).open("rb", buffering=0) as pcm:
                start = struct.unpack("I", pcm.read(4))[0]
                for _ in range(120):
                    pcm.seek(0)
                    count, error = struct.unpack("II", pcm.read(8))
                    if count >= start + 96:
                        break
                    time.sleep(0.05)
                else:
                    raise AssertionError((name, start, count, error))
                pcm.seek(32 + (count - 40) * 4096)
                samples = struct.unpack("40960f", pcm.read(40960 * 4))
            ratios = []
            for off in range(0, len(samples), 4096):
                window = [v * (1 - math.cos(2 * math.pi * i / 4096))
                          for i, v in enumerate(samples[off:off + 4096])]
                amps = [abs(sum(v * cmath.exp(-2j * math.pi * 261.625565 * k * i / 48000)
                                for i, v in enumerate(window))) for k in (1, 2, 3)]
                if amps[0] > 0.1:
                    ratios.append((amps[1] / amps[0], amps[2] / amps[0]))
            assert len(ratios) >= 6, (name, "insufficient signal")
            actual = tuple(map(statistics.median, zip(*ratios)))
            target = {"saw": (0.5, 1/3), "sine": (0, 0), "square": (0, 1/3)}[expected]
            assert all(abs(a - b) < 0.04 for a, b in zip(actual, target)), (name, expected, actual)
            print("PASS", name, expected, "H2/H1, H3/H1", actual)

        if wave:
            spectrum("receiver", "saw")

        for _ in range(60):
            if f"@shoal.fx.{f.pid}@" in Path("/proc/net/unix").read_text():
                break
            time.sleep(0.05)
        else:
            raise AssertionError("Live editor listener unavailable")
        proc = json.loads(f.session.read_bytes())["chains"][0]["processors"][0]
        args = [
            "target/studio-kit/shoal-ladspa",
            "editor",
            bundle,
            plugin["sha256"],
            plugin["label"],
            "1",
        ]

        def launch(a, b, processor, pid):
            data = json.dumps([processor, pid], separators=(",", ":")).encode()
            a.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, len(data) + 4096)
            a.settimeout(5)
            a.send(data)
            return subprocess.Popen(args, stdin=b)

        a, b = socket.socketpair(socket.AF_UNIX, socket.SOCK_DGRAM)
        with a, b:
            editor = launch(a, b, proc, f.pid)
            try:
                assert a.recv(200000) == b"ready"
                # A mapped black parent also reports ready. Check actual pixels.
                for _ in range(30):
                    time.sleep(0.1)
                    image = ImageGrab.grab(xdisplay=display["DISPLAY"])
                    if image.getcolors(256) is None:
                        break
                else:
                    raise AssertionError("Surge editor did not paint")
                # Surge's default skin highlights the selected scene in orange.
                # Check the full aspect ratio and the right-hand output panel.
                left, top, w, h = image.getbbox()
                assert (left, top) == (0, 0) and 1.59 < w / h < 1.62
                assert image.crop((w * 0.85, 0, w, h // 3)).getcolors(32) is None
                # Clear the patch browser on the embedded child and request an
                # Expose. An independently animated meter can hide a stale UI.
                child = ctypes.c_ulong(x.XDefaultRootWindow(connection))
                for _ in range(2):
                    parent = child.value
                    dx, dy = ctypes.c_int(), ctypes.c_int()
                    assert (
                        x.XTranslateCoordinates(
                            connection,
                            parent,
                            parent,
                            w // 3,
                            h // 20,
                            ctypes.byref(dx),
                            ctypes.byref(dy),
                            ctypes.byref(child),
                        )
                        and child.value
                    )
                area = (w // 3, h // 20, w // 3 + 60, h // 20 + 20)
                x.XClearArea(connection, child, *area[:2], 60, 20, 1)
                x.XSync(connection, 0)
                for _ in range(20):
                    time.sleep(0.08)
                    frame = ImageGrab.grab(xdisplay=display["DISPLAY"])
                    if frame.crop(area).convert("L").getextrema()[1] > 100:
                        break
                else:
                    raise AssertionError("Exposed patch browser stayed black")
                xt = ctypes.CDLL("libXtst.so.6")

                def click(rx, ry):
                    xt.XTestFakeMotionEvent(connection, 0, int(w * rx), int(h * ry), 0)
                    x.XSync(connection, 0)
                    for down in (1, 0):
                        xt.XTestFakeButtonEvent(connection, 1, down, 0)
                        x.XSync(connection, 0)
                        time.sleep(0.1)
                    xt.XTestFakeMotionEvent(connection, 0, w // 2, h // 2, 0)
                    x.XSync(connection, 0)

                previous = None
                # Patch forward, category forward, patch back. The last
                # program on the studio install has 157,483 bytes of state.
                arrows = (0.294, 0.194, 0.28)
                if wave:
                    arrows = {"saw": (0.294, 0.28), "sine": (0.294,), "square": (0.294, 0.294)}[wave]
                for arrow in arrows:
                    click(arrow, 0.085)
                    if "SHOAL_LIVE_PATCH" in display:
                        # Only a revision crosses the editor socket. The manager
                        # gets the bank directly from the supervised worker.
                        for _ in range(100):
                            packet = a.recv(2 * 1024 * 1024 + 4096)
                            if packet.startswith(b"live:"):
                                program = int(packet[5:])
                                break
                            assert packet in (b"ready", b"syncing")
                        else:
                            raise AssertionError("Missing live revision")

                        def current(s):
                            return s.get("patches", {}).get(f.rack, {})

                        s = f.wait(lambda s: current(s).get("program") == program
                                   and current(s)["valid"])
                        row = current(s)
                        command = dict(rack=f.rack, id=proc["id"], key="param-1336600346",
                                       value=0.25, generation=row["generation"],
                                       program=program, edit=row["edit"])
                        if previous:
                            publish(dict(live_patch=previous), stale=True)
                        publish(dict(live_patch=command))
                        previous = command
                        s = f.wait(lambda s: current(s)["saved"]
                                   and current(s)["edit"] == command["edit"] + 1, timeout=5)
                        assert s["muted_workers"][0]["pid"] == f.pid
                        proc = json.loads(f.session.read_bytes())["chains"][0]["processors"][0]
                        assert proc["controls"][command["key"]] == 0.25
                        continue
                    for _ in range(100):
                        packet = a.recv(2 * 1024 * 1024 + 4096)
                        if packet.startswith((b"#", b"!")):
                            raise AssertionError("Native editor rejected patch capture")
                        if packet.startswith(b"@"):
                            snapshot = json.loads(packet[1:])
                            break
                        assert packet in (
                            b"ready",
                            b"syncing",
                        ), "Unexpected editor event"
                    else:
                        raise AssertionError("No patch snapshot")
                    for prop in snapshot["state"].values():
                        prop["kind"] = (
                            "bytes-v1:"
                            + hashlib.sha256(prop["value"].encode()).hexdigest()
                        )
                    assert snapshot["state"] != proc["state"]
                    # Allow the same debounce interval as the native editor.
                    time.sleep(0.15)
                    publish(
                        dict(plugin_state=dict(rack=f.rack, id=proc["id"], **snapshot))
                    )
                    saved = json.loads(f.session.read_bytes())["chains"][0][
                        "processors"
                    ][0]
                    assert saved["state"] == snapshot["state"]
                    time.sleep(0.5)
                    assert editor.poll() is None
                    assert f.wait()["muted_workers"][0]["pid"] == f.pid
                    proc = saved
                click(0.03, 0.075)
                for _ in range(20):
                    time.sleep(0.08)
                    frame = ImageGrab.grab(xdisplay=display["DISPLAY"])
                    red, _, blue = frame.getpixel((int(w * 0.015), int(h * 0.075)))
                    if red - blue > 100:
                        break
                else:
                    raise AssertionError("Scene B click did not repaint")
                a.send(b"close")
                assert editor.wait(timeout=4) == 0
                print(
                    "PASS Surge XT full editor, repaint, patch saves, Scene B click and close"
                )
            finally:
                if editor.poll() is None:
                    editor.kill()
                    editor.wait()
        if wave:
            spectrum("receiver", wave)
        if "SHOAL_LIVE_PATCH" in display:
            # Stop a real fresh-instance verifier before it can publish. Only
            # signal direct children of the private service launched above.
            import signal

            def hold():
                for _ in range(500):
                    for pid in Path(f"/proc/{f.p.pid}/task/{f.p.pid}/children").read_text().split():
                        try:
                            if b"verify-editor" in Path(f"/proc/{pid}/cmdline").read_bytes().split(b"\0"):
                                os.kill(int(pid), signal.SIGSTOP)
                                return int(pid)
                        except (FileNotFoundError, ProcessLookupError):
                            pass
                    time.sleep(0.005)
                raise AssertionError("Missing verifier")

            def pending(s):
                return s.get("patch_recovery", {}).get(f.rack, {})

            def change(value):
                row = current(f.wait())
                publish(dict(live_patch=dict(command, program=row["program"], edit=row["edit"],
                                             generation=row["generation"], value=value)))
                f.wait(lambda s: current(s)["edit"] > row["edit"])

            original = f.session.read_bytes()
            backup = f.session.with_suffix(".previous.json")
            last = backup.read_bytes()
            change(0.33)
            pid = hold()
            assert current(f.wait())["checkpoint"]
            os.kill(pid, signal.SIGKILL)
            f.wait(lambda s: current(s)["error"])
            assert f.session.read_bytes() == original and backup.read_bytes() == last
            copy = f.session.with_suffix(".pending-patches")
            superseded = copy.read_bytes()
            change(0.42)
            pid = hold()
            change(0.55)
            f.stop()
            restart()
            s = f.wait(lambda s: pending(s).get("available"))
            assert not current(s) and f.session.read_bytes() == original
            assert backup.read_bytes() == last
            data = copy.read_bytes()
            assert copy.stat().st_mode & 0o777 == 0o600
            assert json.loads(data[32:])[f.rack]["snapshot"]["controls"][command["key"]] == 0.55
            if wave:
                spectrum("verified", wave)
            print("PASS failed verifier, shutdown flush, verified restart")
            f.p.kill()
            f.p.wait(3)
            restart()
            assert f.session.read_bytes() == original and pending(f.wait()) == pending(s)
            os.kill(f.pid, signal.SIGKILL)
            f.wait(lambda s: s["muted_workers"][0]["state"] == "quarantined", timeout=6)
            f.edit("rack-restart", f.rack)
            f.wait(lambda s: (s["muted_workers"][0].get("native") or {}).get("received"), timeout=8)
            assert f.session.read_bytes() == original and pending(f.wait()) == pending(s)
            action = dict(rack=f.rack, token=pending(s)["token"], discard=False)
            old = json.loads(superseded[32:])[f.rack]
            publish(dict(patch_recovery=dict(action, token=old["token"])), stale=True)
            publish(dict(patch_recovery=action))
            f.wait(lambda s: not pending(s))
            proc = json.loads(f.session.read_bytes())["chains"][0]["processors"][0]
            assert proc["controls"][command["key"]] == 0.55
            assert backup.read_bytes() == original
            if wave:
                spectrum("recovered", wave)
            print("PASS forced termination, worker loss and explicit recovery")
            f.stop()
            copy.write_bytes(data)
            restart()
            assert not pending(f.wait())
            f.stop()
            copy.write_bytes(superseded)
            restart()
            status = f.wait(lambda s: (s["muted_workers"][0].get("native") or {}).get("received"))
            assert pending(status)["available"] is False
            publish(dict(patch_recovery=dict(action, token=old["token"], discard=True)))
            assert not pending(f.wait())
            f.stop()
            print("PASS superseded token rejected, stale base blocked and discarded")
            copy.write_bytes(data[:-1])
            restart()
            status = f.wait(lambda s: (s["muted_workers"][0].get("native") or {}).get("received"))
            assert status["patch_recovery_error"] and not pending(status)
            publish(dict(patch_recovery=dict(rack=f.rack, token=status["damaged_checkpoint"], discard=True)))
            assert not f.wait().get("patch_recovery_error")
            assert backup.read_bytes() == original
            print("PASS committed copy ignored and damaged checkpoint isolated")
        if wave:
            f.stop()
            restart()
            spectrum("cold", wave)
        # A stopped editor loads the saved state into a fresh instance.
        a, b = socket.socketpair(socket.AF_UNIX, socket.SOCK_DGRAM)
        with a, b:
            editor = launch(a, b, proc, None)
            try:
                assert a.recv(200000) == b"ready"
                a.send(b"close")
                assert editor.wait(timeout=4) == 0
                print("PASS Surge XT saved patch reopened offline")
            finally:
                if editor.poll() is None:
                    editor.kill()
                    editor.wait()
    f.stop()
