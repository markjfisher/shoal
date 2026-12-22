"""Managed routes with real silence-only filters on a private M0 server."""

from contextlib import ExitStack
from pathlib import Path
from copy import deepcopy
import json, os, runpy, signal, socket, sys, time
from lab import REMOTE, m0
from boundaries import defaults

m2 = runpy.run_path("tests/m2/service.py")
elapsed = m2["elapsed"]
source = Path("tests/m3/sessions/studio.json")
studio = json.loads(source.read_text())
voice, stereo, matrix = [r["plan"]["id"] for r in studio["racks"]]


def worker(s, key=matrix):
    return next(r for r in s["muted_workers"] if r["id"] == key)


def port(key, side, i=0):
    p = next(r for r in studio["racks"] if r["plan"]["id"] == key)["plan"][side][i][
        "port"
    ]
    return dict(
        node=key,
        port="port-" + p["id"].replace("-", ""),
        media="audio",
        channel=p.get("channel"),
    )


def route(key, a, b):
    return dict(key=key, output=a, input=b, paused=None)


def sink(key, ch="FL", out=False):
    return dict(
        node=key,
        port=("monitor_" if out else "playback_") + ch,
        channel=ch,
        media="audio",
    )


class Fixture(m2["Fixture"]):
    def __init__(self, stack):
        super().__init__(stack)
        self.wp = None
        self.base_nodes = 22
        self.external = 16
        self.session.unlink()
        self.run(self.base[0], "--import", source, "studio")

    def configure(self, routes):
        s = json.loads(self.session.read_text())
        s["routes"] = routes
        self.session.write_text(json.dumps(s))

    def service(self):
        self.p = self.start(*self.base, "serve-muted", str(self.server.pid), "--edit")
        s = self.wait()
        assert (
            s["fixture_pid"] == self.server.pid
            and s["service"] == "inactive"
            and s["fixture_routing"]
        )
        assert not any(w["pid"] for w in s["muted_workers"])
        return s

    def edit(self, *args, allow=(0,), expect=None):
        if not expect:
            expect = self.call("rack-preview")["expect"]
        return self.call(*args, "--edit", "--expect", expect, allow=allow)

    def stop(self):
        self.edit("stop", "--release")
        assert self.p.wait(3) == 0

    def bound(self, key=matrix):
        return self.wait(lambda s: worker(s, key)["state"] == "bound")

    def check(self, s):
        assert self.links() == {w["token"]["id"]: w["serial"] for w in s["links"]}
        disk = json.loads(self.session.read_text())
        assert disk["revision"] == s["revision"] and disk["routes"] == [
            r["intent"] for r in s["routes"]
        ]
        assert all(
            r["safety_mute"] and not r["render_permitted"] for r in s["muted_workers"]
        )

    def link(self, *args):
        self.run("pw-link", "-r", REMOTE, *map(str, args))

    def break_link(self, s, key):
        self.link("-d", self.route(s, key)["links"][0]["token"]["id"])
        v = self.wait(lambda s: self.route(s, key)["state"] == "paused")
        assert "Diverged" in self.route(v, key)["reason"]
        return v

    def gone(self, key=matrix, n=None):
        n = n or self.base_nodes + 2
        return self.wait(
            lambda s: worker(s, key)["binding"] is None and len(s["nodes"]) == n
        )

    def crash(self, s, key=matrix):
        os.kill(worker(s, key)["pid"], signal.SIGKILL)
        v = self.gone(key, len(s["nodes"]) - 1)
        assert worker(v, key)["state"] == "quarantined"
        return v


def smoke(f):
    f.service()
    f.edit("activate")
    s = f.settled(3)
    print([(r["intent"]["key"], r["reason"]) for r in s["routes"]])
    f.check(s)
    f.edit("rack-stop", matrix, "--release")
    print([(r["intent"]["key"], r["reason"]) for r in f.gone()["routes"]])
    f.edit("rack-restart", matrix)
    s = f.settled(3)
    f.crash(s)
    f.edit("rack-restart", matrix)
    f.check(f.settled(3))
    f.stop()
    print("PASS smoke")


def source_before_rack(f):
    assert not f.audit()
    f.cmd("+")
    if not f.wp:
        return
    # Policy tears down and republishes all four ports. Wait for the
    # independently observed second set before issuing a reviewed command.
    # The rack-first case deliberately includes this entire transition.
    start = time.monotonic()
    events = []
    while events.count(("+", "Port")) < 8:
        events.extend((op, k) for op, _, k in f.cmd("a") if k in ("Link", "Port"))
        assert elapsed(start) < 2000, events
    assert ("+", "Link") not in events and events.count(("-", "Port")) == 4
    rows = f.dump()
    node = next(
        o["id"]
        for o in rows
        if m0["kind"](o) == "Node" and o["info"]["props"]["node.name"] == "temporary"
    )
    serials = {
        o["info"]["props"]["object.serial"]
        for o in rows
        if m0["kind"](o) == "Port" and o["info"]["props"]["node.id"] == node
    }
    assert len(serials) == 4
    import socket

    with socket.socket(socket.AF_UNIX) as stream:
        stream.settimeout(2)
        stream.connect(str(next((f.root / "shoal").glob("*.sock"))))
        request = dict(
            version=1,
            op="canvas",
            session="studio",
            remote=str(f.socket),
            release=False,
        )
        stream.sendall(json.dumps(request).encode() + b"\n")
        with stream.makefile("rb") as frames:
            for frame in frames:
                assert elapsed(start) < 2000
                cards = json.loads(frame)["projection"][0]["cards"]
                if serials <= {
                    p["record"]["serial"]
                    for c in cards
                    for p in c["inputs"] + c["outputs"]
                }:
                    return
    raise AssertionError("No policy port confirmation")


def cycles(f):
    late = route("source", sink("late", out=True), port(matrix, "inputs", 2))
    paused = deepcopy(studio["routes"][-1])
    paused["paused"] = "Owner paused"
    f.configure([studio["routes"][1], late, paused])
    f.service()
    counts = {}

    def score(label, t, owned, adds, bound=None):
        s = f.settled(owned)
        took = elapsed(t)
        audit = f.audit()
        assert took < 2000 and audit == [("+", "Link")] * adds, (label, took, audit)
        assert f.route(s, "mix")["state"] == "paused"
        f.check(s)
        counts.setdefault(label, []).append([bound, took])
        return s

    def start(label, owned, adds, op=("activate",)):
        t = time.monotonic()
        f.edit(*op)
        while True:
            s = f.call("status", allow=(0, 1, 4))
            if s.get("phase") == "Live" and worker(s)["state"] == "bound":
                break
            assert elapsed(t) < 2000
        return score(label, t, owned, adds, elapsed(t))

    s = start("independent", 1, 1)
    for i in range(5):
        orig = f.links()
        assert f.route(s, "source")["state"] == "waiting"
        t = time.monotonic()
        f.cmd("+")
        s = score("rack-first", t, 2, 1)
        f.cmd("-")
        s = f.settled(1)
        assert f.audit() == [("-", "Link")] and orig == f.links()
        f.edit("rack-stop", matrix)
        f.gone()
        source_before_rack(f)
        s = f.wait(lambda s: len(s["nodes"]) == f.base_nodes + 3)
        assert f.route(s, "source")["state"] == "waiting" and not f.audit()
        f.edit("activate")
        assert worker(f.wait())["state"] == "stopped"
        s = start("source-first", 2, 1, ("rack-restart", matrix))
        siblings = [worker(s, k)["binding"] for k in (voice, stereo)]
        before = worker(s)["binding"]
        f.crash(s)
        assert f.audit() == [("-", "Link")] and f.links() == orig
        f.edit("activate")
        assert worker(f.wait())["state"] == "quarantined"
        s = start("worker", 2, 1, ("rack-restart", matrix))
        assert worker(s)["binding"] != before and siblings == [
            worker(s, k)["binding"] for k in (voice, stereo)
        ]
        f.stop()
        assert f.audit() == [("-", "Link")] * 2
        f.service()
        s = start("service", 2, 2)
        f.edit("activate")
        assert f.wait()["submissions"] == s["submissions"] and f.audit() == []
        generation = s["generation"]
        old_id = f.route(s)["pair"][0][0]["id"]
        old = f.call("rack-preview")["expect"]
        f.server.terminate()
        f.server.wait(3)
        f.socket.unlink(missing_ok=True)
        if i % 2:
            f.env.pop("SHOAL_REVERSE")
        else:
            f.env["SHOAL_REVERSE"] = "1"
        f.server, f.cmd, f.run, f.start, f.dump, _, f.env, f.diag = m0["provision"](
            f.root, f.env, f.start, f.run, f.diag
        )
        # Count creation even if it precedes the first status call.
        t = time.monotonic()
        s = f.wait(
            lambda s: s["generation"] > generation
            and sum(l["owned"] for l in s["links"]) == 1
        )
        assert s["fixture_pid"] == f.server.pid and all(
            w["restart_required"] for w in s["muted_workers"]
        )
        assert f.audit() == [("+", "Link")] and elapsed(t) < 2000
        counts.setdefault("replacement-independent", []).append([None, elapsed(t)])
        assert old_id != f.route(s)["pair"][0][0]["id"]
        f.edit("rack-restart", matrix, expect=old, allow=(3,))
        if f.wp:
            policy(f)
            current = f.wait()
            print(
                "policy transition",
                f.route(current)["reason"],
                f.route(current)["last"],
                f.links(),
                f.wp_events,
            )
            f.check(current)
            assert f.route(current)["state"] == "satisfied" and f.wp_events == [
                ("-", "Link"),
                ("+", "Link"),
            ]
        else:
            f.populate()
        source_before_rack(f)
        f.wait(
            lambda s: len(s["nodes"]) == f.base_nodes + 1
            and len(s["links"]) == f.external + 1
        )
        f.edit("activate")
        assert not any(w["pid"] for w in f.wait()["muted_workers"])
        s = start("replacement-rack", 2, 1, ("rack-restart", matrix))
        for key in (voice, stereo):
            f.edit("rack-restart", key)
            f.bound(key)
        f.cmd("-")
        s = f.settled(1)
        assert f.audit() == [("-", "Link")]
        assert len(f.links()) == f.external + 1
    print("PASS binding and convergence ms", counts)
    f.stop()


def policy(f):
    from boundaries import policy as launch

    w = launch(f)
    f.wp = w
    rows = f.dump()
    f.base_nodes = sum(m0["kind"](o) == "Node" for o in rows)
    f.external = 0
    print(
        "private policy", len(f.links()), "links", f.base_nodes, "nodes", defaults(rows)
    )
    f.wp_events = f.audit()
    return w


def feed(f):
    if not f.wp:
        return studio["routes"][-2]
    return route("feed", sink("games", out=True), port(matrix, "inputs", 2))


def divergence(f):
    if f.wp:
        f.configure([studio["routes"][1], feed(f), studio["routes"][-1]])
    initial = f.links()
    base = defaults(f.dump())
    f.service()
    f.edit("activate")
    s = f.settled(3)
    assert f.audit() == [("+", "Link")] * 3
    for _ in range(10):
        f.edit("activate")
        cur = f.wait()
        assert cur["submissions"] == s["submissions"] and [
            w["pid"] for w in cur["muted_workers"]
        ] == [w["pid"] for w in s["muted_workers"]]
    assert not f.audit()
    f.edit("forget", "mix", "--release")
    s = f.settled(2)
    assert f.audit() == [("-", "Link")]
    v = f.break_link(s, "feed")
    before = f.links()
    assert f.audit() == [("-", "Link")]
    start = time.monotonic()
    for _ in range(25):
        seq = v["observation"]
        f.cmd("t")
        v = f.wait(lambda s: s["observation"] > seq)
    time.sleep(max(0, 30.1 - (time.monotonic() - start)))
    assert f.links() == before and f.audit() == []
    print("PASS 10 repeated activations, 25 changes without repair ms", elapsed(start))
    f.edit("rack-stop", matrix)
    f.gone()
    f.edit("rack-restart", matrix)
    f.bound()
    assert f.links() == before and not f.audit()
    f.stop()
    assert f.audit() == [("-", "Link")]
    f.service()
    f.edit("activate")
    s = f.bound()
    f.check(s)
    assert f.route(s, "feed")["state"] == "paused" and f.audit() == [("+", "Link")]
    assert all(r["intent"]["key"] != "mix" for r in s["routes"])
    f.edit("resume", "feed")
    s = f.settled(2)
    f.check(s)
    assert f.audit() == [("+", "Link")] and f.route(s, "feed")["state"] == "satisfied"
    assert defaults(f.dump()) == base
    f.stop()
    assert f.links() == initial
    print(
        "PASS divergence through restart, resume, no resurrection, defaults and serials"
    )


def safety(f):
    import socket

    f.configure([])
    f.service()
    f.edit("activate")
    s = f.bound()
    ports = worker(s)["binding"]["ports"]
    initial = f.links()
    base = defaults(f.dump())
    # Foreign link satisfying saved intent.
    f.link(ports[3][1]["id"], "recorder_sink:playback_FL")
    external = f.links()
    assert len(external) == len(initial) + 1
    f.wait(
        lambda s: len(s["links"]) == len(external)
        and all(
            l["facts"]["state"] == "active"
            for l in s["links"]
            if l["token"]["id"] not in initial
        )
    )
    f.edit("add", json.dumps([studio["routes"][-1]]))
    s = f.wait()
    assert (
        f.route(s, "mix")["links"][0]["owner"] == "external" and s["submissions"] == 0
    )
    f.edit("add", json.dumps([feed(f)]))
    s = f.settled(1)
    # Existing M2 checks ownership across the entire selection before comparing labels.
    legs = [
        dict(
            existing=f.route(s, k)["links"][0]["token"],
            pair=f.route(s, k)["pair"],
            contributors=[],
            label="",
        )
        for k in ["feed", "mix"]
    ]
    request = dict(
        version=1,
        op="patch",
        session="studio",
        remote=str(f.socket),
        release=True,
        edit=True,
        expect=s["expect"],
        argument=json.dumps(dict(legs=legs, remove=True, stereo=False)),
    )
    with socket.socket(socket.AF_UNIX) as stream:
        stream.settimeout(3)
        stream.connect(str(next((f.root / "shoal").glob("*.sock"))))
        stream.sendall(json.dumps(request).encode() + b"\n")
        response = json.loads(stream.makefile("rb").readline())
    assert response["code"] == 2 and "External link" in response["message"], response
    f.check(s)
    assert f.audit() == [("+", "Link")] * 2
    # A foreign monitor closes the loop through an existing foreign match.
    f.link("recorder_sink:monitor_FL", ports[0][1]["id"])
    v = f.wait(
        lambda s: f.route(s, "mix")["state"] == "paused"
        and all(
            l["facts"]["state"] == "active"
            for l in s["links"]
            if l["token"]["id"] not in initial
        )
    )
    assert "feedback" in f.route(v, "mix")["reason"]
    f.edit("resume", "mix", allow=(2,))
    now = f.links()
    assert external.items() <= now.items() and f.audit() == [("+", "Link")]
    f.edit("forget", "mix")
    assert f.links() == now and not f.audit()
    assert defaults(f.dump()) == base
    f.edit("rack-stop", matrix, allow=(2,))
    f.stop()
    assert f.links() == initial
    print(
        "PASS external satisfaction, mixed refusal, monitor cycle, ownership and release guard"
    )


def stereo_case(f, fail=None):
    f.configure([])
    if fail:
        f.env["SHOAL_TEST_REJECT_RIGHT"] = "1"
        if fail == "interrupted":
            f.env["SHOAL_INTERRUPT"] = "compensation"
    f.service()
    f.edit("activate")
    f.bound(stereo)
    pair = [
        route(ch, sink("games", ch, True), port(stereo, "inputs", i))
        for i, ch in enumerate(["FL", "FR"])
    ]
    ticket = f.edit("add", json.dumps(pair))["id"]
    if fail == "interrupted":
        assert f.p.wait(3) == 72
        del f.env["SHOAL_INTERRUPT"]
        s = f.service()
        assert f.audit() == [("+", "Link"), ("-", "Link")]
        assert all(w["restart_required"] for w in s["muted_workers"])
        f.edit("activate")
        f.edit("rack-restart", stereo)
        s = f.bound(stereo)
        assert all(r["state"] == "paused" for r in s["routes"]) and not f.audit()
    elif fail:
        s = f.wait()
        result = f.call("result", ticket)
        assert result["outcome"] == "failed" and "Rolled back" in result["result"]
        assert all(r["state"] == "paused" for r in s["routes"])
        assert f.audit() == [("+", "Link"), ("-", "Link")]
    else:
        s = f.settled(2)
        assert f.audit() == [("+", "Link")] * 2
        left = f.route(s, "FL")["links"]
        f.edit("forget", "FR", "--release")
        assert f.route(f.settled(1), "FL")["links"] == left
        f.stop()
        f.service()
        f.edit("activate")
        s = f.settled(1)
        assert len(s["routes"]) == 1 and f.route(s, "FL")["state"] == "satisfied"
    f.check(s)
    f.stop()
    print("PASS stereo", fail or "independent deletion")


def stereo_tests(f):
    stereo_case(f)


def rollback(f):
    stereo_case(f, "rejected")


def interrupted(f):
    stereo_case(f, "interrupted")


def provision(f):
    if f.wp:
        f.configure([studio["routes"][1], feed(f), studio["routes"][-1]])


def storage(f):
    provision(f)
    f.service()
    f.edit("activate")
    s = f.settled(3)
    backup = f.session.with_suffix(".previous.json")
    assert not backup.exists(), "restoration should not create a backup"
    backup.mkdir()
    f.edit("forget", "feed", "--release", allow=(4,))
    f.check(s)
    assert f.call("status", allow=(4,))["fault"]
    f.p.kill()
    print("PASS storage freeze, intent and link retained")


def crash(f):
    provision(f)
    f.service()
    f.edit("activate")
    s = f.settled(3)
    f.p.kill()
    f.p.wait(3)
    t = time.monotonic()
    while len(f.links()) != f.external:
        assert elapsed(t) < 5000
    print("PASS active manager cleanup ms", elapsed(t))
    f.service()
    f.edit("activate")
    s = f.wait()
    assert not s["submissions"] and all(r["state"] == "paused" for r in s["routes"])
    f.edit("rack-restart", matrix)
    s = f.bound()
    assert not s["submissions"]
    f.edit("resume", "mix")
    f.check(f.settled(1))
    f.stop()
    print("PASS uncertain recovery with explicit restart and resume")


def idle_preview(f, previous, rack):
    # Link removal and the follower's RUNNING -> IDLE transition can be
    # distinct publications. Observe the manager's own confirmed projection.
    node = worker(previous, rack)["binding"]["node"]
    request = dict(
        version=1, remote=str(f.socket), session="studio", op="canvas", release=False
    )
    with socket.socket(socket.AF_UNIX) as client:
        client.settimeout(3)
        client.connect(str(next((f.root / "shoal").glob("*.sock"))))
        client.sendall((json.dumps(request) + "\n").encode())
        end = time.monotonic() + 3
        with client.makefile("rb") as frames:
            while time.monotonic() < end:
                v = json.loads(frames.readline())
                assert v["phase"] == "Live" and v["instance"] == previous["instance"]
                assert v["revision"] == previous["revision"] and not v["pending"]
                assert (
                    v["links"] == previous["links"]
                    and v["routes"] == previous["routes"]
                )
                card = next(
                    c for c in v["projection"][0]["cards"] if c["node"]["key"] == node
                )
                if card["node"]["record"]["state"] == "idle":
                    return v
    raise AssertionError("No confirmed idle worker after residual removal")


def residual(f):
    f.env["SHOAL_TEST_HOLD_ROLLBACK"] = "1"
    f.env["SHOAL_TEST_REJECT_RIGHT"] = "1"
    f.configure([])
    f.service()
    f.edit("activate")
    f.bound(stereo)
    pair = [
        route(ch, sink("games", ch, True), port(stereo, "inputs", i))
        for i, ch in enumerate(["FL", "FR"])
    ]
    ticket = f.edit("add", json.dumps(pair))["id"]
    t = time.monotonic()
    while elapsed(t) < 7000:
        s = f.call("status", allow=(0, 1, 4))
        if s.get("pending") and s["pending"]["unknown"]:
            break
        time.sleep(0.05)
    assert s["pending"]["unknown"] and "still present" in str(s["pending"])
    assert f.call("result", ticket)["outcome"] == "unknown"
    assert all(r["paused"] for r in json.loads(f.session.read_text())["routes"])
    f.edit("activate", allow=(3,))
    assert f.audit() == [("+", "Link")]
    f.link("-d", f.route(s, "FL")["links"][0]["token"]["id"])
    v = f.settled(0)
    assert (
        f.audit() == [("-", "Link")] and f.call("result", ticket)["outcome"] == "failed"
    )
    assert all(r["state"] == "paused" for r in v["routes"])
    idle = idle_preview(f, v, stereo)
    # A stale release must still be rejected. Use only the reviewed idle
    # snapshot for the real teardown, without replaying a rejected command.
    stale = v if v["expect"] != idle["expect"] else s
    refused = f.edit("stop", "--release", expect=stale["expect"], allow=(3,))
    assert "Stale" in refused["message"] and f.p.poll() is None
    f.check(idle)
    assert not f.audit()
    assert f.call("rack-preview")["expect"] == idle["expect"]
    f.edit("stop", "--release", expect=idle["expect"])
    assert f.p.wait(3) == 0
    print("Residual removal / idle observations", v["observation"], idle["observation"])
    print(
        "PASS failed compensation visible, unknown inhibited until external cleanup",
        elapsed(t),
    )


def holds(f):
    f.configure([route("chain", port(voice, "outputs"), port(matrix, "inputs"))])
    f.service()
    f.edit("activate")
    s = f.settled(1)
    f.crash(s, voice)
    f.edit("rack-stop", matrix)
    f.wait(lambda s: len(s["nodes"]) == f.base_nodes + 1)
    f.stop()
    f.service()
    f.edit("activate")
    s = f.bound(stereo)
    assert all(worker(s, key)["restart_required"] for key in (voice, matrix))
    assert not s["submissions"]
    f.edit("rack-restart", voice)
    f.bound(voice)
    f.edit("rack-restart", matrix)
    s = f.settled(1)
    f.check(s)
    assert f.audit() == [("+", "Link"), ("-", "Link"), ("+", "Link")]
    f.stop()
    print("PASS rack to rack, stopped and failed holds across manager restart")


def gap(f):
    # Hold the coordinator during another reviewed edit. The observer
    # continues publishing, so a link-only loss can be hidden by a later
    # endpoint retirement in the latest-only mailbox.
    f.env["SHOAL_DELAY_DISPATCH"] = "1"
    f.cmd("+")
    f.configure([route("source", sink("late", out=True), port(matrix, "inputs", 2))])
    f.service()
    f.edit("activate")
    s = f.settled(1)
    assert f.audit() == [("+", "Link")]
    ticket = f.call("rack-preview")["expect"]
    child = f.start(
        *f.base,
        "add",
        json.dumps([studio["routes"][1]]),
        "--edit",
        "--expect",
        ticket,
        "--json"
    )
    start = time.monotonic()
    while len(json.loads(f.session.read_text())["routes"]) < 2:
        assert elapsed(start) < 2000 and child.poll() is None
    f.link("-d", f.route(s, "source")["links"][0]["token"]["id"])
    for _ in range(3):
        f.cmd("t")
        time.sleep(0.04)
    f.cmd("-")
    assert child.wait(2) == 0
    v = f.wait(lambda v: f.route(v, "source")["state"] == "paused")
    assert "observation gap" in f.route(v, "source")["reason"]
    f.cmd("+")
    s = f.wait(lambda v: len(v["nodes"]) == 26)
    f.check(s)
    assert f.audit() == [("-", "Link")]
    f.stop()
    print("PASS lost ordering persisted for review, no replay of stale client addition")


def app_policy(f):
    assert f.wp
    f.service()
    f.edit("activate")
    s = f.settled(2)
    assert f.route(s, "feed")["state"] == "waiting"
    assert f.route(s, "existing")["state"] == "waiting"
    assert f.audit() == [("+", "Link")] * 2
    print("BLOCKED original App0 monitor under policy", f.route(s, "feed")["reason"])
    f.check(s)
    f.stop()


def gui(f):
    sys.path.insert(0, str(Path("tests/m1").resolve()))
    from patch import Panel, it, f as qa

    screen = qa.display(stack)
    it.CLI = f.base[0]
    it.OUT = Path("target/c4")
    it.OUT.mkdir(exist_ok=True, parents=True)
    d = Panel(f.start, screen, f.env, f.socket)

    def shot(name, expected):
        t = time.monotonic()
        while True:
            d.send("frame")
            v = d.view
            assert not v["patching"]
            if (len(v["positions"]), v["ports"], v["links"]) == expected:
                break
            assert elapsed(t) < 3000
        d.send("fit")
        if name != "stopped":
            # Move the selected rack into the gap between App0 and Games.
            node = worker(s)["binding"]["node"]["id"]
            src = f.route(s, "feed")["pair"][0][0]["id"]
            start = d.point(node)
            dest = d.point(src, 470, -62)
            d.pointer("down", start)
            d.pointer("move", dest)
            d.pointer("up", dest)
            d.send("frame")
            assert node in d.view["selected"]
        d.capture(name)

    f.service()
    f.edit("activate")
    s = f.settled(3)
    shot("managed", (25, 98, 19))
    f.edit("pause", "mix")
    f.edit("rack-stop", matrix, "--release")
    s = f.gone()
    assert (
        f.route(s, "feed")["state"] == "waiting"
        and f.route(s, "mix")["state"] == "paused"
    )
    shot("stopped", (24, 93, 17))
    f.edit("rack-restart", matrix)
    s = f.settled(2)
    assert (
        f.route(s, "feed")["state"] == "satisfied"
        and f.route(s, "mix")["state"] == "paused"
    )
    shot("restored", (25, 98, 18))
    d.close()
    f.check(s)
    f.edit("resume", "mix")
    f.check(f.settled(3))
    f.stop()
    print("PASS visual review and explicit resume")


if __name__ == "__main__":
    for case in sys.argv[1:] or [
        "smoke",
        "cycles",
        "safety",
        "stereo_tests",
        "rollback",
        "interrupted",
        "storage",
        "crash",
        "residual",
        "holds",
        "gap",
        "divergence",
    ]:
        with ExitStack() as stack:
            f = Fixture(stack)
            if case.startswith("wp-"):
                policy(f)
                globals()[case[3:]](f)
                assert f.wp.poll() is None
            else:
                globals()[case](f)
