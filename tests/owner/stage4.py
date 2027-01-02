"""Private capacity/latency qualification. Run through stage4.sh only."""

from repatch import ExitStack, Fixture, Lab, REMOTE
import hashlib
import json
import math
import mmap
import os
import socket
import struct
import sys
import threading
import time
from pathlib import Path

clock = time.perf_counter
root = Path("target/s4").resolve()
case = sys.argv[1]
q = int(sys.argv[2])
kit = Path(sys.argv[3] if len(sys.argv) > 3 else "target/studio-kit").resolve()
assert os.getpid() <= 2 and os.environ["DISPLAY"] == ":99"
for namespace in ("net", "mnt"):
    assert os.stat("/proc/self/ns/" + namespace).st_ino != int(os.environ["OUTER_" + namespace.upper()])
assert q in (1024, 256, 128)


def document():
    s = json.loads((root / "source").read_bytes())

    # The owner's fixture has known processor roles. Refuse a different layout.
    def names(i):
        return [
            p["plugin"]["name"]
            for c in s["chains"]
            if c["rack"] == s["racks"][i]["plan"]["id"]
            for p in c["processors"]
        ]

    assert names(4)[0] == "ZamCompX2" and not names(1)
    if case != "small":
        assert (
            names(6) == ["Jun-6 V", "Rev PLATE-140", "Chorus JUN-6"]
            and names(8) == ["Pigments"]
            and names(7) == ["Surge XT"]
        )
    choose = {
        "editors": [4, 1, 6, 8],
        "six": [4, 1],
        "small": [4, 1],
        "mixed": [4, 1, 6, 8],
        "studio": [4, 1, 0, 2, 3, *range(5, 14)],
    }[case]
    racks = [s["racks"][i] for i in choose]
    if case == "six":
        import uuid

        for j, template in enumerate([8] * 4 + [7] * 2):
            rack = s["racks"][template]
            key = rack["plan"]["id"]
            chain = next(c for c in s["chains"] if c["rack"] == key)
            node = next(n for n in s["nodes"] if n["key"] == key)
            raw = json.dumps([rack, chain, node])
            ids = {key, chain["processors"][0]["id"], rack["plan"]["midi"]["input"]["id"]}
            for port in chain["network"]["inputs"] + chain["network"]["outputs"]:
                ids.add(port["id"])
            for out in rack["plan"]["outputs"]:
                ids.add(out["port"]["id"])
            for old in ids:
                raw = raw.replace(old, str(uuid.uuid4()))
            rack, chain, node = json.loads(raw)
            rack["name"] = f"Instrument {j}"
            inst = chain["processors"][0]
            inst["presets"] = {
                f"Test {k}": dict(controls=inst["controls"], state=inst["state"]) for k in range(10)
            }
            if j < 5:
                graph = chain["network"]
                for effect in next(c for c in s["chains"] if c["rack"] == s["racks"][6]["plan"]["id"])[
                    "processors"
                ][1:]:
                    fx = dict(effect, id=str(uuid.uuid4()))
                    chain["processors"].append(fx)
                    graph["nodes"].append(dict(id=fx["id"], kind="plugin", name=fx["plugin"]["name"]))
                    for edge in list(graph["cables"]):
                        if edge["to"][0] == chain["rack"]:
                            target = edge["to"]
                            edge["to"] = [fx["id"], target[1]]
                            graph["cables"].append({"from": edge["to"], "to": target, "weight": 1.0})
            racks.append(rack)
            s["chains"].append(chain)
            s["nodes"].append(node)
    ids = [r["plan"]["id"] for r in racks]
    chains = [c for c in s["chains"] if c["rack"] in ids]
    for r in racks:
        plan = r["plan"]
        if "master" in plan:
            plan["master"]["mute"] = False
        for o in plan["outputs"]:
            o["mute"] = False
    return dict(
        schema=s["schema"],
        uuid=s["uuid"],
        revision=0,
        racks=racks,
        chains=chains,
        nodes=[n for n in s["nodes"] if n["key"] in ids],
        routes=[],
        bookmarks=[],
    )


class Trial(Fixture):
    def __init__(self, stack, doc):
        self.__dict__.update(vars(Lab(stack, q)))
        self.socket = self.root / REMOTE
        self.session = root / "scratch/studio.json"
        self.base = [kit / "shoal-engine", "--remote", self.socket, "--session", "studio"]
        self.env.update(
            XDG_DATA_HOME=self.root / "data",
            SHOAL_PLUGIN_CONFIG_HOME=self.root / "profile",
            SHOAL_D5_PRIVATE=f"{self.socket}:{self.server.pid}",
            SHOAL_SESSION_FILE=self.session,
            DISPLAY=":99",
            WAYLAND_DISPLAY=os.environ["WAYLAND_DISPLAY"],
            SHOAL_PATCH_TIMINGS="1",
            SHOAL_LIVE_PATCH="1",
        )
        (self.root / "data").mkdir(exist_ok=True)
        (self.root / "data/yabridge").symlink_to(Path.home() / ".local/share/yabridge")
        profile = self.root / "profile/shoal"
        profile.mkdir(parents=True, exist_ok=True)
        if case == "studio":
            (profile / "ladspa-folders.json").write_text(
                json.dumps([str(Path.home() / "audio/plugins/ladspa")])
            )
        (profile / "vst3-folders.json").write_text(
            json.dumps(
                ([str(Path.home() / ".vst3/yabridge")] if case != "small" else []) + ["/usr/lib/vst3"]
            )
        )
        data = json.dumps(doc, separators=(",", ":")).encode()
        self.session.write_bytes(data)
        t = clock()
        print("bytes", len(data))
        self.p = self.start(
            *self.base, "serve-live", str(self.server.pid), hashlib.sha256(data).hexdigest()
        )
        time.sleep(0.35)
        if self.p.poll() is not None:
            raise RuntimeError(self.p.stdout.read()[:300])
        self.wait(lambda s: not s["studio"]["scanning"], timeout=90)
        print("scan", clock() - t)
        t = clock()
        self.edit("activate")
        last = None
        while True:
            s = self.call("status", allow=(0, 1, 4))
            ws = s["muted_workers"]
            ready = [
                i
                for i, w in enumerate(ws)
                if w["state"] == "bound" and (w["native"] or {}).get("received")
            ]
            if last != ready:
                print("ready", round(clock() - t, 3), ready)
                last = ready
            if len(ready) == len(doc["racks"]):
                break
            if clock() - t > 55:
                raise RuntimeError([(w["state"], w["fault"]) for w in ws])
            time.sleep(0.06)
        self.workers = ws


def summary(xs):
    a = sorted(xs)
    return [len(a), *[round(a[math.ceil(len(a) * p) - 1], 3) for p in (0.5, 0.95, 1)]]


def role(f, path):
    pid = int(path.name)
    key = (
        "service"
        if pid == f.p.pid
        else (
            "gui"
            if pid == getattr(f, "gui", None)
            else "workers" if any(w["pid"] == pid for w in f.workers) else "other"
        )
    )
    comm = (path / "comm").read_text().strip()
    if key == "other" and ("wine" in comm or "yabridge" in comm or ".exe" in comm):
        key = "bridge"
    return key


def memory(f):
    # Summed RSS double-counts shared mappings. Keep point-in-time PSS separate.
    totals = {}
    for path in Path("/proc").glob("[0-9]*"):
        try:
            k = role(f, path)
            if k == "other":
                continue

            def kb(file, name):
                return int(
                    next(
                        l for l in (path / file).read_text().splitlines() if l.startswith(name + ":")
                    ).split()[1]
                )

            row = totals.setdefault(k, [0, 0])
            row[0] += kb("smaps_rollup", "Pss")
            row[1] += kb("status", "VmHWM")
        except (OSError, StopIteration):
            continue
    print(
        "memory PSS/sum HWM MiB", {k: [round(v / 1024, 1) for v in pair] for k, pair in totals.items()}
    )


def resources(f):
    result = {}
    for path in Path("/proc").glob("[0-9]*"):
        try:
            key = role(f, path)
            data = (path / "stat").read_text().rsplit(")", 1)[1].split()
            times = result.setdefault(key, [0, 0, 0])
            times[0] += sum(map(int, data[11:13])) / os.sysconf("SC_CLK_TCK")
            times[1] += int(data[21]) * os.sysconf("SC_PAGE_SIZE") / (1024**2)
            times[2] += 1
        except (OSError, ValueError):
            pass
    return result


def measure(f, label, run):
    a = resources(f)
    t = clock()
    run()
    dt = clock() - t
    b = resources(f)
    print(
        label,
        round(dt, 3),
        {k: [round(100 * (v[0] - a[k][0]) / dt, 1), round(v[1]), v[2]] for k, v in b.items() if k in a},
    )


def link_audio(f, doc):
    pins = lambda d: f.run("pw-link", "-r", REMOTE, d).splitlines()
    ins, outs = pins("-i"), pins("-o")
    for i, r in enumerate(doc["racks"]):
        rid = r["plan"]["id"]
        for pin in ins:
            if rid in pin and any(p["port"]["id"].replace("-", "") in pin for p in r["plan"]["inputs"]):
                f.link("tone:lane-0", pin.strip())
        for pin in outs:
            if rid in pin and any(
                p["port"]["id"].replace("-", "") in pin for p in r["plan"]["outputs"]
            ):
                f.link(pin.strip(), "receiver:lane-0" if i == 1 else f"monitor{i}:lane-0")
                if q < 1024 or case == "editors":
                    break


def link_midi(f, doc):
    ins = f.run("pw-link", "-r", REMOTE, "-i").splitlines()
    for r in doc["racks"]:
        midi = r["plan"].get("midi")
        if midi and midi["input"]:
            pin = next(p.strip() for p in ins if midi["input"]["id"].replace("-", "") in p)
            f.link("pw-midiplay:output_1", pin)


def audio(f, doc):
    probe = f.root / "probe"
    f.run(
        "cc",
        "-DSHOAL_PROBE_TIMESTAMPS",
        "tests/d5/probe.c",
        "-o",
        probe,
        *f.run("pkg-config", "--cflags", "--libs", "libpipewire-0.3").split(),
    )
    f.probes = {}
    blocks = 15000000 // q
    for name, source in [
        ("tone", "1"),
        ("receiver", "0"),
        *[(f"monitor{i}", "0") for i in range(len(doc["racks"])) if i != 1],
    ]:
        f.probes[name] = f.start(
            probe,
            str(f.server.pid),
            source,
            str(q),
            "1",
            str(blocks if not name.startswith("monitor") else 12000000 // q),
            "0",
            name,
        )
    time.sleep(0.24)
    link_audio(f, doc)
    time.sleep(0.4)
    if case != "small":
        path = f.root / "notes.mid"
        track = (
            bytes.fromhex("8140903060")
            + bytes.fromhex("6080300000903060") * 400
            + bytes.fromhex("6080300000ff2f00")
        )
        path.write_bytes(
            bytes.fromhex("4d546864000000060000000100604d54726b")
            + len(track).to_bytes(4, "big")
            + track
        )
        player = f.start("pw-midiplay", "-R", REMOTE, "--target", "0", path)
        time.sleep(0.25)
        link_midi(f, doc)
        time.sleep(1.2)
        f.player = player
        assert player.poll() is None
    with (f.root / "receiver").open("rb") as fp:
        pcm = mmap.mmap(fp.fileno(), 0, access=mmap.ACCESS_READ)
    print("probe", struct.unpack_from("II", pcm))
    return pcm, blocks


def request(f, op, arg, ticket, hold=None):
    req = dict(
        version=1,
        session="studio",
        remote=str(f.socket),
        op=op,
        edit=True,
        release=False,
        expect=ticket,
        argument=json.dumps(arg),
    )
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.settimeout(15)
    sock.connect(str(next((f.root / "shoal").glob("*.sock"))))
    sock.sendall(json.dumps(req).encode() + b"\n")
    reply = json.loads(sock.makefile("rb").readline())
    if hold is not None:
        hold.append(sock)
    else:
        sock.close()
    return reply


def browse(f, doc, stack):
    import ctypes as ct
    import subprocess
    from PIL import ImageGrab

    x = ct.CDLL("libX11.so.6")
    x.XOpenDisplay.restype = ct.c_void_p
    d = ct.c_void_p(x.XOpenDisplay(None))
    assert d.value
    atoms = (
        "_NET_WM_PID _NET_WM_NAME _NET_WM_ICON_NAME _NET_WM_WINDOW_TYPE "
        "_NET_WM_WINDOW_TYPE_NORMAL _NET_WM_STATE _NET_WM_ICON UTF8_STRING "
        "WM_PROTOCOLS WM_DELETE_WINDOW _XEMBED _XEMBED_INFO"
    )
    for atom in atoms.split():
        x.XInternAtom(d, atom.encode(), 0)
    x.XSync(d, 0)
    editors = []
    for index in [2, 3]:
        rack = doc["racks"][index]["plan"]["id"]
        for proc in next(c for c in doc["chains"] if c["rack"] == rack)["processors"]:
            p = proc["plugin"]
            assert p["name"] in ["Pigments", "Rev PLATE-140", "Jun-6 V", "Chorus JUN-6"]
            bundle = Path.home() / ".vst3/yabridge" / (p["name"] + ".vst3")
            a, b = socket.socketpair(socket.AF_UNIX, socket.SOCK_DGRAM)
            data = json.dumps([proc, f.workers[index]["pid"]], separators=(",", ":")).encode()
            a.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, len(data) + 4096)
            a.settimeout(6)
            a.send(data)
            editor = stack.enter_context(
                subprocess.Popen(
                    [kit / "shoal-ladspa", "editor", bundle, p["sha256"], p["label"], "1"],
                    stdin=b,
                    env=f.env,
                )
            )
            stack.callback(editor.kill)
            b.close()
            assert a.recv(200000) == b"ready"
            editors.append((a, editor))
            print("editor", p["name"])
    measure(f, "open", lambda: time.sleep(2))
    img = ImageGrab.grab(xdisplay=":99")
    # Owner installation at 75% Pigments scale, on the private display only.
    assert img.size[0] >= 960 and img.size[1] >= 600
    xt = ct.CDLL("libXtst.so.6")

    def click(direction):
        xt.XTestFakeMotionEvent(d, 0, 574 if direction else 585, 16, 0)
        x.XSync(d, 0)
        for down in [1, 0]:
            xt.XTestFakeButtonEvent(d, 1, down, 0)
            x.XSync(d, 0)
            time.sleep(0.05)

    def row():
        return f.call("status")["patches"].get(rack, {})

    for i in range(10):
        t = clock()
        click(i % 2)
        for _ in range(350):
            pkt = a.recv(2048)
            if pkt.startswith(b"live:"):
                break
            assert pkt in [b"ready", b"syncing"]
        if not pkt.startswith(b"live:"):
            raise RuntimeError("no live event")
        program = int(pkt[5:])
        for _ in range(350):
            r = row()
            if r.get("program", 0) >= program and r["valid"]:
                program = r["program"]
                break
            time.sleep(0.01)
        assert r["valid"] and r["program"] == program
        start = clock()
        cmd = dict(
            rack=rack,
            id=proc["id"],
            key="param-0",
            value=0.25 if i % 2 else 0.65,
            generation=r["generation"],
            program=program,
            edit=r["edit"],
        )
        resp = request(f, "rack-plugin", dict(live_patch=cmd), f.call("rack-preview")["expect"])
        assert not resp["code"], resp.get("message")
        while True:
            current = row()
            assert current["program"] == program, "newer program during edit"
            if current["edit"] > r["edit"]:
                break
            assert clock() - t < 6
        ack = clock()
        line = doc["racks"][1]["plan"]["id"]
        result = request(
            f,
            "rack-commit",
            dict(address=dict(rack=line, processor=line, key="mute"), values=[not i % 2]),
            f.call("rack-preview")["expect"],
        )
        assert not result["code"], result.get("message")
        other = clock()
        worker = f.wait(
            lambda s: s["muted_workers"][1]["requested_sequence"]
            == s["muted_workers"][1]["applied_sequence"]
        )["muted_workers"][1]
        print("mute-confirm", round(1000 * (clock() - ack)), worker["applied_sequence"])
        time.sleep(0.4)
        signal = max(
            o["peak"] for o in f.call("status")["muted_workers"][3]["native"]["meters"]["outputs"]
        )
        print("volume", cmd["value"], signal)
        while not row()["saved"]:
            assert clock() - t < 15
            time.sleep(0.03)
        print(
            "patch", program, [round(1000 * v) for v in (start - t, ack - t, other - ack, clock() - t)]
        )
    # Coalesced edits can invalidate the first live notification.
    for direction in (False, True, False, True, False):
        click(direction)
    t = clock()
    f.wait(
        lambda s: s["patches"][rack]["program"] > program and s["patches"][rack]["saved"], timeout=12
    )
    assert all(w["native"]["samples"] for w in f.call("status")["muted_workers"])
    print("burst saved", round(1000 * (clock() - t)))
    for a, editor in reversed(editors):
        a.send(b"close")
        editor.wait(6)
        a.close()
    # Save a last verified point and interrupt the following recovery candidate.
    original = f.session.read_bytes()
    r = row()
    cmd.update(program=r["program"], edit=r["edit"], value=0.43)
    response = request(f, "rack-plugin", dict(live_patch=cmd), f.call("rack-preview")["expect"])
    assert not response["code"], response.get("message")
    f.wait(lambda s: s["patches"][rack]["edit"] > r["edit"] and s["patches"][rack]["checkpoint"])
    f.stop()
    assert original == f.session.read_bytes()
    f.p = f.start(*f.base, "serve-live", str(f.server.pid), hashlib.sha256(original).hexdigest())
    f.wait(lambda s: not s["studio"]["scanning"], timeout=30)
    f.edit("activate")
    state = f.wait(
        lambda s: s.get("patch_recovery", {}).get(rack, {}).get("available")
        and all((w["native"] or {}).get("received") for w in s["muted_workers"]),
        timeout=40,
    )
    assert f.session.read_bytes() == original
    # The probe rejects discontinuous driver positions. Begin a fresh
    # recording epoch after the deliberate interruption.
    f.player.terminate()
    f.player.wait(3)
    for name, probe in f.probes.items():
        probe.terminate()
        probe.wait(3)
        (f.root / name).unlink()
    pcm, blocks = audio(f, doc)
    assert struct.unpack_from("II", pcm)[1] == 0
    action = dict(
        patch_recovery=dict(rack=rack, token=state["patch_recovery"][rack]["token"], discard=False)
    )
    dest = next(c for c in doc["chains"] if c["rack"] == doc["racks"][0]["plan"]["id"])

    def compete(label, arg):
        results = []
        token = f.call("rack-preview")["expect"]
        t = clock()
        th = threading.Thread(target=lambda: results.append(request(f, "rack-plugin", arg, token)))
        th.start()
        time.sleep(0.25)
        start = clock()
        hold = []
        other = request(
            f,
            "rack-plugin-adjust",
            dict(
                set=dict(
                    rack=dest["rack"],
                    id=dest["processors"][0]["id"],
                    key="p10",
                    value=0.5,
                    temporary=True,
                )
            ),
            f.call("rack-preview")["expect"],
            hold,
        )
        print(
            label,
            "concurrent preview",
            round(1000 * (clock() - start)),
            other["code"],
            other.get("message", "").split(" · ")[0],
        )
        for sock in hold:
            sock.close()
        th.join()
        print(
            label,
            "reply",
            round(1000 * (clock() - t)),
            results[0]["code"],
            results[0].get("message", "").split(" · ")[0],
        )
        if results[0]["code"]:
            t = clock()
            response = request(f, "rack-plugin", arg, f.call("rack-preview")["expect"])
            print(label, "retry", round(1000 * (clock() - t)), response["code"])
            assert not response["code"], response.get("message")

    compete("recover", action)

    def actual():
        return next(c for c in json.loads(f.session.read_bytes())["chains"] if c["rack"] == rack)[
            "processors"
        ][0]["controls"]["param-0"]

    assert actual() == 0.43
    preset = dict(rack=rack, id=proc["id"], name="Trial")
    for arg in [
        dict(save_preset=preset),
        dict(set=dict(rack=rack, id=proc["id"], key="param-0", value=0.15, temporary=False)),
    ]:
        response = request(f, "rack-plugin", arg, f.call("rack-preview")["expect"])
        assert not response["code"], response.get("message")
    assert actual() == 0.15
    compete("preset", dict(apply_preset=dict(preset, factory=False)))
    assert actual() == 0.43
    done, err = struct.unpack_from("II", pcm)
    assert 0 < done < blocks and not err
    print("recovery PCM blocks", done)


def run(f, doc, stack):
    pcm, blocks = audio(f, doc)
    status = f.call("status")
    assert all(w["render_permitted"] and w["native"]["samples"] for w in status["muted_workers"])
    print(
        "workers",
        [
            (w["callbacks"], w["native"]["samples"], w["render_permitted"])
            for w in status["muted_workers"]
        ],
    )
    print(
        "signals",
        [
            (
                max((o["peak"] for o in w["native"]["meters"]["outputs"]), default=0)
                if w["native"]["meters"]
                else None
            )
            for w in status["muted_workers"]
        ],
    )
    measure(f, "idle", lambda: time.sleep(2))
    f.env.update(LIBGL_ALWAYS_SOFTWARE="1")
    gui = f.start(f.base[0], "--remote", f.socket, "--gui", "--session", "studio", "--attach")
    f.gui = gui.pid
    time.sleep(2)
    assert gui.poll() is None
    measure(f, "attached", lambda: time.sleep(2))
    if case == "editors":
        browse(f, doc, stack)
        gui.terminate()
        f.stop()
        return
    slow = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    slow.settimeout(4)
    slow.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 1024)
    slow.connect(str(next((f.root / "shoal").glob("*.sock"))))
    slow.sendall(
        json.dumps(
            dict(
                version=1,
                session="studio",
                remote=str(f.socket),
                op="canvas",
                edit=False,
                release=False,
            )
        ).encode()
        + b"\n"
    )
    time.sleep(0.1)
    assert b"canvas_version" in slow.recv(64, socket.MSG_PEEK)
    rid, line = [r["plan"]["id"] for r in doc["racks"][:2]]
    pid = next(c["processors"][0]["id"] for c in doc["chains"] if c["rack"] == rid)

    def makeup(i, temp=False):
        return dict(set=dict(rack=rid, id=pid, key="p10", value=1 + (i % 20) * 0.1, temporary=temp))

    ticket = lambda: f.call("rack-preview")["expect"]

    gestures_only = "--gesture" in sys.argv[4:]
    hold = []

    def gesture():
        times = []
        commands = []
        for i in range(90 if gestures_only or case != "six" else 30):
            t = clock()
            token = ticket()
            start = clock()
            reply = request(f, "rack-plugin-adjust", makeup(i, True), token, hold)
            commands.append((clock() - start) * 1000)
            assert not reply["code"], reply.get("message")
            times.append((clock() - t) * 1000)
            while len(hold) > 1:
                hold.pop(0).close()
            time.sleep(max(0, 0.025 - (clock() - t)))
        print("gesture", summary(times), "command", summary(commands))
        if not gestures_only:
            release()  # Preserve the original full-run CPU interval.

    def release():
        start = clock()
        assert not request(f, "rack-plugin", makeup(9), ticket())["code"]
        print("release ms", round((clock() - start) * 1000, 2))
        hold.pop().close()

    if gestures_only:
        with (f.root / "monitor0").open("rb") as fp:
            target = mmap.mmap(fp.fileno(), 0, access=mmap.ACCESS_READ)
        probes = [pcm, target]
        first = [struct.unpack_from("I", probe)[0] + 1 for probe in probes]
    measure(f, "preview", gesture)
    if gestures_only:
        last = [struct.unpack_from("I", probe)[0] for probe in probes]
        release()
        for label, probe, lo, hi in zip(["line", "target"], probes, first, last):
            assert lo < hi < 12000000 // q and not struct.unpack_from("I", probe, 4)[0]
            levels = []
            for k in range(lo, hi):
                samples = struct.unpack_from(f"{q}f", probe, 32 + k * 4 * q)
                levels.append(math.sqrt(sum(x * x for x in samples) / q))
            print(
                label,
                "blocks",
                len(levels),
                "silent",
                levels.count(0),
                "RMS",
                min(levels),
                max(levels),
            )
            assert all(math.isfinite(level) and level > 0 for level in levels)
        target.close()

    if "--check-preview" in sys.argv[4:]:
        # Exercise the real service on the private document after publication.
        path = f.session
        saved = path.read_bytes()
        mtime = path.stat().st_mtime_ns
        changed = json.loads(saved)
        assert changed["revision"] == 1
        name = changed["racks"][0]["name"].encode()
        other = saved.replace(name, b"Z" * len(name), 1)
        assert other != saved
        tok = ticket()
        path.write_bytes(other)
        os.utime(path, ns=(mtime, mtime))
        op = "rack-plugin-adjust"
        preview = makeup(1, True)
        stale = request(f, op, preview, tok)
        assert stale["code"] == 3 and "Stale session on disk" in stale["message"], stale
        path.write_bytes(b"{")
        assert request(f, op, preview, tok)["code"] == 4
        path.write_bytes(saved + b" ")
        assert not request(f, op, preview, tok, hold)["code"]
        replay = request(f, op, preview, tok)
        assert replay["code"] and "Stale" in replay["message"], replay
        bad = makeup(2, True)
        bad["set"]["key"] = "missing"
        conflict = request(f, op, bad, ticket())
        assert "Cancel temporary" in conflict["message"], conflict
        bad["set"].update(key="p10", value=100000)
        invalid = request(f, op, bad, ticket())
        assert invalid["code"] and "Invalid value" in invalid["message"], invalid
        hold.pop().close()
        cutoff = clock() + 3
        while True:
            unknown = request(f, op, dict(set=dict(bad["set"], key="missing")), ticket())
            if "Invalid port key" in unknown["message"]:
                break
            assert clock() < cutoff, unknown
            time.sleep(0.02)
        assert path.read_bytes() == saved + b" "
        print("preview guards passed")

    def saves():
        times = []
        for i in range(6 if kit.name == "profile" else 20):
            tok = ticket()
            t = clock()
            reply = request(f, "rack-plugin", makeup(i), tok)
            assert not reply["code"], reply.get("message")
            times.append((clock() - t) * 1000)
        print("saves", summary(times))

    if not gestures_only:
        measure(f, "saved", saves)

    def contest():
        seq = f.call("status")["muted_workers"][1]["applied_sequence"]
        for key, values in [("mute", [True, False]), ("trim", [-12, 0])]:
            ack, heard, observed = [], [], []
            for i in range(20):
                token = ticket()
                result = []
                th = threading.Thread(
                    target=lambda: result.append(request(f, "rack-plugin", makeup(i), token))
                )
                th.start()
                time.sleep(0.003)
                level = values[i % 2]
                arg = dict(address=dict(rack=line, processor=line, key=key), values=[level])
                start = clock()
                k = struct.unpack_from("I", pcm)[0]
                reply = request(f, "rack-commit", arg, ticket())
                if reply["code"] and "Stale, replayed" in reply.get("message", ""):
                    print("refresh", key, i)
                    reply = request(f, "rack-commit", arg, ticket())
                ack.append(1000 * (clock() - start))
                th.join()
                assert result and not result[0]["code"], result
                assert not reply["code"], reply.get("message")
                peak = None
                while clock() - start < 5:
                    done = struct.unpack_from("I", pcm)[0]
                    if done > k:
                        peak = math.sqrt(
                            sum(v * v for v in struct.unpack_from(f"{q}f", pcm, 32 + k * 4 * q)) / q
                        )
                        if (
                            (level == 0 and peak > (0.05 if q < 1024 else 0.09))
                            or (
                                key == "trim"
                                and level
                                and 0.012 < peak < (0.035 if q < 1024 else 0.075)
                            )
                            or (key == "mute" and level and peak == 0)
                        ):
                            stamp = struct.unpack_from("Q", pcm, 32 + blocks * q * 4 + k * 8)[0] / 1e9
                            heard.append(1000 * (stamp - start))
                            break
                        k += 1
                    else:
                        time.sleep(0.001)
                else:
                    raise RuntimeError(("no PCM change", key, level, peak))
                for _ in range(80):
                    w = f.call("status")["muted_workers"][1]
                    if seq < w["applied_sequence"] == w["requested_sequence"]:
                        seq = w["applied_sequence"]
                        break
                    time.sleep(0.004)
                else:
                    raise RuntimeError(
                        ("no ack", w["applied_sequence"], w["requested_sequence"], w["audio_applied"])
                    )
                observed.append(1000 * (clock() - start))
            print(
                key,
                "commit",
                summary(ack),
                "pcm",
                summary(heard),
                "confirmed after pcm",
                summary(observed),
            )

    if not gestures_only:
        if kit.name == "profile":
            Path("/tmp/slow").touch()
            measure(f, "delayed", saves)
        else:
            measure(f, "contest", contest)
    status = f.call("status")
    print("limits", status["limits"])
    print(
        "deadlines",
        [
            (
                w["native"]["late"],
                w["native"]["peak_render_ns"],
                w["native"]["queue_peak"],
                w["native"]["progress"]["xruns"],
            )
            for w in status["muted_workers"]
        ][:16],
    )
    done, err = struct.unpack_from("II", pcm)
    stamps = struct.unpack_from(f"{done}Q", pcm, 32 + blocks * q * 4)
    print(
        "jitter", summary([abs((b - a) * 1e-6 - q / 48) for a, b in zip(stamps, stamps[1:])]), done, err
    )
    assert gui.poll() is None
    memory(f)
    slow.close()
    gui.terminate()
    assert err == 0 and 0 < done < blocks
    print("probe end", struct.unpack_from("II", pcm))
    f.stop()


with ExitStack() as stack:
    doc = document()
    f = Trial(stack, doc)
    run(f, doc, stack)
