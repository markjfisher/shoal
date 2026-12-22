"""Private PipeWire only. Exercise the actual headless CLI as a separate process."""

from contextlib import ExitStack
from pathlib import Path
import json, os, runpy, socket, subprocess as sp, sys, time

m0 = runpy.run_path("tests/m0/check.py")
CLI = Path(os.environ.get("SHOAL_SERVICE_CLI", "target/debug/shoal")).absolute()
SOURCE = Path("tests/m2/sessions/v1.json").absolute()


class Fixture:
    def __init__(self, stack):
        (
            self.server,
            self.cmd,
            self.run,
            self.start,
            self.dump,
            self.root,
            self.env,
            self.diag,
        ) = m0["fixture"](stack)
        self.socket = self.root / m0["REMOTE"]
        self.env["XDG_DATA_HOME"] = str(self.root / "data")
        self.session = self.root / "data/shoal/sessions/studio.json"
        self.base = [CLI, "--remote", self.socket, "--session", "studio"]
        self.pairs = m0["PAIRS"]
        self.populate()
        self.run(CLI, "--import", SOURCE, "studio")

    def populate(self):
        for pair in self.pairs:
            self.run("pw-link", "-r", m0["REMOTE"], *pair)
        self.cmd("a")

    def links(self):
        return {
            r["id"]: r["info"]["props"]["object.serial"]
            for r in self.dump()
            if m0["kind"](r) == "Link"
        }

    def audit(self):
        return [(op, k) for op, _, k in self.cmd("a") if k == "Link"]

    def call(self, *args, allow=(0, 1)):
        r = sp.run(
            [*self.base, *args, "--json"],
            env=self.env,
            capture_output=True,
            text=True,
            timeout=7,
        )
        assert r.returncode in allow, (args, r.returncode, r.stdout[:500], r.stderr)
        val = json.loads(r.stdout)
        assert val["code"] == r.returncode and val["version"] == 1
        return val

    def wait(self, condition=lambda s: True, timeout=2):
        end = time.monotonic() + timeout
        while True:
            s = self.call("status", allow=(0, 1, 4))
            if s.get("phase") == "Live" and not s["pending"] and condition(s):
                return s
            assert time.monotonic() < end, (
                self.p.poll(),
                [
                    (r["intent"]["key"], r["state"], r["reason"], r["last"])
                    for r in s.get("routes", [])
                ],
            )
            time.sleep(0.016)

    def service(self):
        self.p = self.start(*self.base, "serve")
        s = self.wait()
        assert s["service"] == "inactive"
        return s

    def edit(self, *args, expect=None, allow=(0,)):
        if not expect:
            expect = self.wait()["expect"]
        return self.call(*args, "--expect", expect, allow=allow)

    def stop(self):
        self.edit("stop")
        self.p.wait(3)

    def route(self, s, key="record-left"):
        return next(r for r in s["routes"] if r["intent"]["key"] == key)

    def settled(self, count):
        return self.wait(lambda s: sum(l["owned"] for l in s["links"]) == count)


def elapsed(t):
    return round((time.monotonic() - t) * 1000, 2)


def divergence(f, wp=False):
    if wp:
        f.env["GIO_USE_VFS"] = "local"
        bus = f.start("dbus-daemon", "--session", "--nofork", "--print-address=1")
        f.env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().decode().strip()
        with (f.root / "policy.log").open("wb") as log:
            w = f.start("wireplumber", "-p", "policy", stderr=log)
        time.sleep(1)
        assert w.poll() is None and any(
            r.get("info", {}).get("props", {}).get("application.name")
            == "WirePlumber (policy)"
            for r in f.dump()
        )
        print("policy settled links", len(f.links()))
    f.service()
    f.edit("activate")
    s = f.settled(1)
    token = f.route(s)["links"][0]["token"]["id"]
    external = f.links()
    del external[token]
    f.audit()
    f.run("pw-link", "-r", m0["REMOTE"], "-d", str(token))
    s = f.wait(lambda s: f.route(s)["state"] == "paused")
    assert "Diverged" in f.route(s)["intent"]["paused"]
    assert f.audit() == [("-", "Link")]
    print("diverged", wp, f.route(s)["reason"])
    stream = socket.socket(socket.AF_UNIX)
    stream.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 1024)
    stream.connect(str(next((f.root / "shoal").glob("*.sock"))))
    stream.sendall(
        (
            json.dumps(
                dict(
                    version=1,
                    remote=str(f.socket),
                    session="studio",
                    op="watch",
                    release=False,
                )
            )
            + "\n"
        ).encode()
    )
    start = time.monotonic()
    for _ in range(45):
        f.cmd("t")
        time.sleep(0.042)
    busy = f.wait()
    assert busy["submissions"] == 1 and busy["observation"] >= s["observation"] + 25
    time.sleep(max(0, 30.2 - (time.monotonic() - start)))
    assert f.links() == external and f.audit() == []
    stream.close()
    t = time.monotonic()
    current = f.wait()
    links = {w["token"]["id"]: w["serial"] for w in current["links"]}
    assert (
        links == external
        and elapsed(t) < 5000
        and current["limits"]["disconnected_watchers"] > 0
    )
    print(
        "stall/divergence ms",
        elapsed(start),
        "resync ms",
        elapsed(t),
        "limits",
        current["limits"],
    )
    f.stop()
    f.service()
    f.edit("activate")
    s = f.wait(lambda s: s["service"] == "active")
    assert s["submissions"] == 0 and f.route(s)["state"] == "paused" and f.audit() == []
    f.edit("resume", "record-left")
    s = f.settled(1)
    assert f.audit() == [("+", "Link")] and s["submissions"] == 1
    f.stop()
    if wp:
        assert w.poll() is None
        print("policy warnings", (f.root / "policy.log").read_text().count("W "))
        w.terminate()
    print("PASS divergence", wp)


def cycles(f):
    external = f.links()
    f.service()
    times = {}

    def record(label, n, fn):
        t = time.monotonic()
        fn()
        s = f.settled(n)
        delay = elapsed(t)
        assert delay < 2000 and f.audit() == [("+", "Link")], (label, s["submissions"])
        times.setdefault(label, []).append(delay)
        return s

    s = record("initial", 1, lambda: f.edit("activate"))
    assert len(f.links()) == 17
    for _ in range(10):
        f.edit("activate")
        s = f.settled(1)
        assert s["submissions"] == 1
    assert not f.audit()
    for i in range(5):
        record("late", 2, lambda: f.cmd("+"))
        f.cmd("-")
        s = f.wait(lambda s: f.route(s, "late-arrival")["state"] == "waiting")
        assert f.audit() == [("-", "Link")]
        record("return", 2, lambda: f.cmd("+"))
        f.cmd("-")
        f.wait(lambda s: f.route(s, "late-arrival")["state"] == "waiting")
        assert f.audit() == [("-", "Link")]
        f.stop()
        assert f.links() == external and f.audit() == [("-", "Link")]
        f.service()
        assert f.links() == external
        record("service", 1, lambda: f.edit("activate"))
        generation = f.wait()["generation"]
        f.server.terminate()
        f.server.wait(3)
        f.socket.unlink(missing_ok=True)
        assert f.call("status", allow=(0, 1, 4))
        if i % 2:
            f.env.pop("SHOAL_REVERSE")
        else:
            f.env["SHOAL_REVERSE"] = "1"
        f.server, f.cmd, f.run, f.start, f.dump, _, f.env, f.diag = m0["provision"](
            f.root, f.env, f.start, f.run, f.diag
        )
        f.populate()
        t = time.monotonic()
        s = f.wait(
            lambda s: s["generation"] > generation
            and sum(l["owned"] for l in s["links"]) == 1
        )
        delay = elapsed(t)
        assert delay < 2000 and f.audit() == [("+", "Link")]
        times.setdefault("server", []).append(delay)
        external = f.links()
        del external[f.route(s)["links"][0]["token"]["id"]]
        print("cycle", i + 1, "generation", s["generation"], s["submissions"])
    print("PASS activation x10 and five cycles ms", times)
    f.stop()


def endpoints(f):
    s = json.loads(f.session.read_text())

    def route(key, node, port, ch):
        return dict(
            key=key,
            output=dict(node=node, port=port, channel=ch, media="audio"),
            input=s["routes"][1]["input"],
            paused=None,
        )

    extra = [
        route("hardware", "interface", "capture_AUX0", "AUX0"),
        route("app-mix", "app", "monitor_FR", "FR"),
    ]
    s["routes"].extend(extra)
    f.session.write_text(json.dumps(s))
    initial = f.links()
    f.service()
    t = time.monotonic()
    f.edit("activate")
    data = f.settled(3)
    print("fan-in and fan-out ms", elapsed(t))
    assert elapsed(t) < 2000 and f.audit() == [("+", "Link")] * 3
    assert all(
        f.route(data, k)["links"][0]["owner"] == "service"
        for k in ("hardware", "app-mix", "record-left")
    )
    f.edit("forget", "existing")
    assert not f.audit() and initial.items() <= f.links().items()
    f.edit("forget", "late-arrival")
    f.cmd("+")
    f.edit("pause", "record-left")
    assert f.route(f.settled(3))["state"] == "paused" and not f.audit()
    f.edit("forget", "record-left", allow=(2,))
    assert not f.audit()
    ticket = f.edit("forget", "record-left", "--release")["id"]
    f.settled(2)
    assert "absent" in f.call("result", ticket)["result"]
    assert f.audit() == [("-", "Link")]
    f.stop()
    assert f.links() == initial
    f.service()
    f.edit("activate")
    f.settled(2)
    assert f.audit().count(("+", "Link")) == 2
    f.stop()
    print(
        "PASS hardware, application, extra contributors, pause, owned/external/missing forget"
    )


def failure(f):
    data = json.loads(f.session.read_text())
    pair = data["routes"][1:3]
    pair[1]["paused"] = None
    data["routes"] = []
    f.session.write_text(json.dumps(data))
    f.env["SHOAL_TEST_REJECT_RIGHT"] = "1"
    f.service()
    f.edit("activate")
    ticket = f.edit("add", json.dumps(pair))["id"]
    s = f.wait(lambda s: len(s["routes"]) == 2)
    result = f.call("result", ticket)
    assert "Rolled back" in result["result"] and "Failed" in result["result"], result
    assert all(r["state"] == "paused" for r in s["routes"])
    assert f.audit() == [("+", "Link"), ("-", "Link")]
    f.stop()
    print("PASS stereo", result)


def crash(f):
    f.service()
    f.edit("activate")
    f.settled(1)
    t = time.monotonic()
    f.p.kill()
    f.p.wait(3)
    while len(f.links()) != 16:
        assert elapsed(t) < 5000
    delta = elapsed(t)
    f.audit()
    s = f.service()
    assert all(r["state"] == "paused" for r in s["routes"])
    f.edit("activate")
    assert f.wait()["submissions"] == 0 and not f.audit()
    f.stop()
    print("PASS crash removal ms", delta)


def interruption(f, stage):
    f.env["SHOAL_INTERRUPT"] = stage
    if stage == "compensation":
        data = json.loads(f.session.read_text())
        pair = data["routes"][1:3]
        pair[1]["paused"] = None
        data["routes"] = []
        f.session.write_text(json.dumps(data))
        f.env["SHOAL_TEST_REJECT_RIGHT"] = "1"
    f.service()
    f.edit("activate")
    if stage == "deletion":
        f.settled(1)
        f.edit("forget", "record-left", "--release", allow=(4,))
    elif stage == "compensation":
        f.edit("add", json.dumps(pair))
    assert f.p.wait(3) == 72
    del f.env["SHOAL_INTERRUPT"]
    time.sleep(0.12)
    assert len(f.links()) == 16
    events = f.audit()
    s = f.service()
    assert all(r["state"] == "paused" for r in s["routes"])
    if stage == "deletion":
        assert not any(r["intent"]["key"] == "record-left" for r in s["routes"])
    f.edit("activate")
    assert f.wait()["submissions"] == 0 and not f.audit()
    f.stop()
    print("PASS interruption", stage, events)


def order(f):
    data = json.loads(f.session.read_text())
    data["nodes"].append(
        dict(
            key="second",
            selector={"virtual": {"class": "Audio/Sink", "name": "partner"}},
        )
    )
    data["routes"] = data["routes"][3:]
    data["routes"][0]["output"]["node"] = "second"
    f.session.write_text(json.dumps(data))
    f.service()
    f.edit("activate")
    times = []

    def observe(n):
        s = f.wait(lambda s: len(s["nodes"]) == n and not s["pending"])
        assert f.route(s, "late-arrival")["state"] == "waiting"

    for arrive, leave in [("+p", "-P"), ("p+", "P-")]:
        for _ in range(5):
            f.cmd(arrive[0])
            observe(23)
            t = time.monotonic()
            f.cmd(arrive[1])
            f.settled(1)
            times.append(elapsed(t))
            assert f.audit() == [("+", "Link")]
            f.cmd(leave[0])
            observe(23)
            f.cmd(leave[1])
            observe(22)
            assert f.audit() == [("-", "Link")]
    assert max(times) < 2000
    f.stop()
    print("PASS source-first and destination-first ms", times)


def collision(f):
    f.service()
    f.edit("activate")
    s = f.settled(1)
    orig = f.links()
    f.cmd("c")
    s = f.wait(lambda s: f.route(s)["state"] == "paused")
    assert f.links() == orig
    f.cmd("C")
    s = f.wait(lambda s: len(s["nodes"]) == 22)
    assert f.route(s)["state"] == "paused" and f.links() == orig
    f.edit("resume", "record-left")
    assert f.settled(1)["submissions"] == 1
    f.stop()
    print("PASS collision quarantine after binding")


def unsafe(f):
    data = json.loads(f.session.read_text())
    r = json.loads(json.dumps(data["routes"][1]))
    r["key"] = "feedback"
    r["output"]["node"], r["input"]["node"] = "record", "games"
    data["routes"].append(r)
    f.session.write_text(json.dumps(data))
    f.service()
    f.edit("activate")
    s = f.wait(lambda s: s["service"] == "active")
    assert f.route(s)["state"] == f.route(s, "feedback")["state"] == "blocked"
    f.cmd("+")
    s = f.settled(1)
    assert f.route(s, "late-arrival")["state"] == "satisfied"
    assert f.audit() == [("+", "Link")]
    f.stop()
    print("PASS combined cycle blocked and unrelated late arrival restored")


def ipc(f):
    assert f.call("status", allow=(4,))["code"] == 4
    assert not (f.root / "shoal").exists()
    assert json.loads(f.run(CLI, "--validate", SOURCE, "--json"))["code"] == 0
    preview = sp.run(
        [CLI, "--remote", f.socket, "--dry-run", SOURCE, "--json"],
        env=f.env,
        capture_output=True,
        text=True,
    )
    assert preview.returncode == 1 and json.loads(preview.stdout)["code"] == 1
    assert not f.audit()
    s = f.service()
    assert s["code"] == 1
    assert f.call("serve", allow=(4,))["code"] == 4
    sock = next((f.root / "shoal").glob("*.sock"))
    assert sock.parent.stat().st_mode & 0o077 == 0

    def raw(payload):
        with socket.socket(socket.AF_UNIX) as stream:
            stream.settimeout(3)
            stream.connect(str(sock))
            stream.sendall(payload)
            return json.loads(stream.makefile("rb").readline())

    msg = dict(
        version=2, op="status", session="studio", remote=str(f.socket), release=False
    )
    assert raw(json.dumps(msg).encode() + b"\n")["code"] == 2
    assert raw(b"x" * (s["limits"]["frame"] + 1))["code"] == 2
    assert raw(b"{}\n")["code"] == 2
    old = s["expect"]
    f.cmd("t")
    f.wait(lambda v: v["observation"] > s["observation"])
    f.edit("activate", expect=old, allow=(3,))
    response = f.edit("activate")
    f.settled(1)
    f.edit("activate", expect=response["id"], allow=(3,))
    assert f.call("result", response["id"])["code"] == 0
    detail = f.call("explain", "record-left")
    assert (
        len(detail["routes"]) == 1
        and detail["revision"] == json.loads(f.session.read_text())["revision"]
    )
    assert f.route(detail)["links"][0]["serial"] in f.links().values()
    f.call("explain", "unrecognised", allow=(2,))
    watcher = f.start(*f.base, "watch", "--json")
    first = json.loads(watcher.stdout.readline())
    f.cmd("t")
    import select

    assert select.select([watcher.stdout], [], [], 3)[0]
    second = json.loads(watcher.stdout.readline())
    assert first["sequence"] + 1 == second["sequence"]
    watcher.terminate()
    for i in range(130):
        f.edit("activate")
    assert f.call("result", response["id"])["code"] == 1
    assert f.audit() == [("+", "Link")]
    print(
        "PASS IPC version, frame, replay, stale, convergence, eviction, ordered updates",
        f.wait()["limits"],
    )
    f.stop()
    # A controlled same-uid test responder sends a gap to the real CLI.
    with socket.socket(socket.AF_UNIX) as server:
        server.bind(str(sock))
        server.listen()
        c = f.start(*f.base, "watch", "--json")
        server.settimeout(3)
        conn, _ = server.accept()
        with conn:
            assert conn.recv(4096)
            second["sequence"] += 1
            conn.sendall(
                b"".join(json.dumps(v).encode() + b"\n" for v in (first, second))
            )
            assert c.wait(3) == 3
    sock.unlink()
    t = time.monotonic()
    s = f.service()
    assert {w["token"]["id"]: w["serial"] for w in s["links"]} == f.links() and elapsed(
        t
    ) < 5000
    assert f.call("result", response["id"])["code"] == 1
    print("PASS forced gap and exact full resync ms", elapsed(t))
    f.stop()


def storage(f):
    f.service()
    f.edit("activate")
    data = f.settled(1)
    saved = f.session.read_bytes()
    orig = f.links()
    # Replace the backup destination with a directory in disposable storage.
    backup = f.session.with_suffix(".previous.json")
    assert not backup.exists(), "restoration should not create a backup"
    backup.mkdir()
    f.edit("forget", "record-left", "--release", allow=(4,))
    assert f.links() == orig and f.session.read_bytes() == saved
    s = f.call("status", allow=(4,))
    assert s["fault"] and s["submissions"] == data["submissions"]
    f.p.kill()
    print("PASS failed durable removal retains live link and intent, freezes writes")


def uncertain(f):
    f.service()
    f.edit("activate")
    f.settled(1)
    client = next(
        r["id"]
        for r in f.dump()
        if m0["kind"](r) == "Client"
        and int(r["info"]["props"].get("application.process.id", 0)) == f.p.pid
    )
    f.run("pw-cli", "-r", m0["REMOTE"], "destroy", str(client))
    s = f.wait(lambda s: s["generation"] > 1)
    assert s["service"] == "inactive" and "uncertain" in f.route(s)["intent"]["paused"]
    f.edit("activate")
    assert f.wait()["submissions"] == 1 and len(f.links()) == 16
    f.stop()
    print("PASS same-server connection loss requires review")


def duplicate(f):
    f.env["SHOAL_DELAY_DISPATCH"] = "1"
    gate = f.root / "dispatch"
    f.env["SHOAL_DISPATCH_SIGNAL"] = str(gate)
    f.service()
    f.edit("activate")
    end = time.monotonic() + 1
    while not gate.exists():
        assert time.monotonic() < end
        time.sleep(0.01)
    f.run(
        "pw-link",
        "-r",
        m0["REMOTE"],
        "games_sink:monitor_FL",
        "recorder_sink:playback_FL",
    )
    s = f.wait(lambda s: f.route(s)["state"] == "satisfied")
    assert f.route(s)["links"][0]["owner"] == "external"
    assert f.audit() == [("+", "Link")]
    f.edit("forget", "record-left")
    f.stop()
    assert not f.audit() and len(f.links()) == 17
    print("PASS concurrent external creation preserved", f.route(s)["last"])


def paused_cycle(f):
    f.service()
    f.edit("activate")
    f.settled(1)
    f.cmd("+")
    s = f.settled(2)
    link = f.route(s, "late-arrival")["links"][0]["token"]["id"]
    f.run("pw-link", "-r", m0["REMOTE"], "-d", str(link))
    f.wait(lambda s: f.route(s, "late-arrival")["state"] == "paused")
    f.cmd("-")
    f.wait(lambda s: len(s["nodes"]) == 22)
    f.audit()
    f.cmd("+")
    s = f.wait(lambda s: len(s["nodes"]) == 23)
    assert f.route(s, "late-arrival")["state"] == "paused" and not f.audit()
    f.stop()
    print("PASS endpoint cycling cannot clear divergence")


def measure(f):
    import statistics

    t = time.monotonic()
    f.service()
    cold = elapsed(t)
    t = time.monotonic()
    f.edit("activate")
    f.settled(1)
    activation = elapsed(t)
    samples = []
    for _ in range(40):
        t = time.monotonic()
        s = f.call("status")
        samples.append(elapsed(t))
    ticks = lambda: sum(
        map(int, Path(f"/proc/{f.p.pid}/stat").read_text().split()[13:15])
    )
    start = ticks()
    t = time.monotonic()
    time.sleep(5)
    duration = time.monotonic() - t
    cpu = 100 * (ticks() - start) / os.sysconf("SC_CLK_TCK") / duration
    mem = next(
        line
        for line in Path(f"/proc/{f.p.pid}/status").read_text().splitlines()
        if line.startswith("VmRSS")
    )
    assert f.audit() == [("+", "Link")] and s["submissions"] == 1
    print(
        "cold/activation ms",
        cold,
        activation,
        "status n/p50/p95/max ms",
        len(samples),
        statistics.median(samples),
        sorted(samples)[37],
        max(samples),
    )
    print("idle seconds", round(duration, 3), "CPU % one core", round(cpu, 3), mem)
    print(f.run(*f.base, "explain", "record-left"))
    f.stop()
    print("PASS release measurement")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("requires assertions")
    for mode in sys.argv[1:] or [
        "cycles",
        "order",
        "endpoints",
        "collision",
        "unsafe",
        "duplicate",
        "paused_cycle",
        "uncertain",
        "storage",
        "ipc",
        "failure",
        "crash",
        "creation",
        "confirmation",
        "deletion",
        "compensation",
        "divergence",
        "policy",
    ]:
        with ExitStack() as stack:
            f = Fixture(stack)
            if mode == "policy":
                divergence(f, True)
            elif mode in ["creation", "confirmation", "deletion", "compensation"]:
                interruption(f, mode)
            else:
                globals()[mode](f)
