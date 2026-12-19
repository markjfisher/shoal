"""Headless manager exercise. Requires service-qa and the private M0 fixture."""

from contextlib import ExitStack
import json, socket, sys, time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "m2"))
from service import Fixture, CLI, elapsed

sample = Path("tests/m3/sessions/studio.json")
doc = json.loads(sample.read_text())
mono = doc["racks"][0]
rack = mono["plan"]["id"]
strip = mono["plan"]["outputs"][0]
address = dict(rack=rack, processor=strip["port"]["id"], key="trim")


def change(*values, addr=address):
    return json.dumps(dict(address=addr, values=values))


class Model(Fixture):
    def __init__(self, stack):
        super().__init__(stack)
        self.base[-1] = "model"
        self.session = self.session.with_name("model.json")
        self.run(CLI, "--import", sample, "model")
        self.log = stack.enter_context((self.root / "trace").open("wb"))

    def launch(self, editable=True, **env):
        self.env.update(env)
        self.p = self.start(
            *self.base,
            "serve-model",
            *(["--edit"] if editable else []),
            stderr=self.log,
        )
        for key in env:
            del self.env[key]
        return self.wait()

    def update(self, *args, **kwargs):
        return self.edit(*args, "--edit", **kwargs)

    def stop(self):
        self.update("stop")
        assert self.p.wait(3) == 0

    def read(self):
        return json.loads(self.session.read_text())

    def adjust(self):
        proc = self.start(
            *self.base,
            "rack-adjust",
            change(*([-4] * 255), -8),
            "--edit",
            "--expect",
            self.wait()["expect"],
            "--json",
        )
        assert json.loads(proc.stdout.readline())["code"] == 0
        return proc


def head(s):
    return next(r for r in s["racks"] if r["id"] == rack)


def basic(f):
    before = f.session.read_bytes()
    links = f.links()
    f.launch(False)
    f.update("rack-restart", rack, allow=(2,))
    f.stop()
    s = f.launch()
    f.edit("rack-restart", rack, allow=(2,))
    f.update("activate", allow=(2,))
    f.update("rack-remove", doc["racks"][2]["plan"]["id"], allow=(2,))
    assert f.session.read_bytes() == before
    assert f.call("rack-preview")["plan"]
    result = f.update("rack-restart", rack)
    f.update("rack-stop", rack, expect=result["id"], allow=(3,))
    f.update("rack-remove", rack, allow=(2,))
    f.update("rack-edit", json.dumps(mono), allow=(2,))
    f.update("rack-commit", change(25), allow=(2,))
    f.update("rack-adjust", change(*([0] * 257)), allow=(2,))
    f.update("rack-adjust", change(False, addr=dict(address, key="mute")), allow=(2,))
    p = f.adjust()
    r = head(f.wait())
    assert r["transient"]["target"] == -8 and r["coalesced"] == 255 and r["safety_mute"]
    f.update("rack-adjust", change(0), allow=(2,))
    f.update("rack-cancel", rack)
    assert p.wait(3) == 0 and head(f.wait())["transient"] is None
    p = f.adjust()
    p.kill()
    f.wait(lambda s: head(s)["transient"] is None, 3)
    assert (
        before == f.session.read_bytes()
        and not f.session.with_suffix(".previous.json").exists()
    )
    p = f.adjust()
    old = f.read()
    ticket = f.update("rack-commit", change(-7))["id"]
    assert p.wait(3) == 0 and f.call("result", ticket)["outcome"] == "complete"
    s = f.wait()
    r = head(s)
    assert not r["transient"] and r["model_ack"] and r["audio_applied"] is None
    assert r["committed"]["plan"]["outputs"][0]["trim_db"] == -7
    assert s["revision"] == 1
    old["revision"] = 1
    f.update("layout", json.dumps(old), allow=(2,))
    layout = f.read()
    layout["nodes"][0]["position"] = [41, 42]
    f.update("layout", json.dumps(layout))
    assert f.read() == dict(layout, revision=2)
    f.update("rack-stop", rack)
    f.update("rack-remove", rack)
    snap = f.wait()
    assert "muted and unrouted" in str(f.call("rack-preview", json.dumps(mono))["plan"])
    assert f.wait()["expect"] == snap["expect"]
    f.update("rack-create", json.dumps(mono), expect=snap["expect"])
    f.update("rack-edit", json.dumps(dict(mono, name="Edited")))
    assert head(f.wait())["committed"]["name"] == "Edited"
    f.update("forget", "mix")
    assert len(f.read()["racks"]) == 3 and f.links() == links and not f.audit()
    f.stop()
    print(
        "PASS edit access, guards, replay, 256→1 lease, cancel, disconnect, explicit commit, layout and route independence"
    )


def parameters(f):
    f.launch()
    f.update("rack-restart", rack)
    source = mono["plan"]["inputs"][0]["port"]["id"]
    for key, processor, value in [
        ("gain", source, -8),
        ({"send": source}, strip["port"]["id"], -0.5),
        ("mute", strip["port"]["id"], False),
        ("bypass", strip["port"]["id"], True),
    ]:
        f.update(
            "rack-commit",
            change(value, addr=dict(rack=rack, key=key, processor=processor)),
        )
    r = head(f.wait())
    assert r["model_ack"]["target"] == r["committed"] and r["safety_mute"]
    p = r["committed"]["plan"]
    assert p["inputs"][0]["gain_db"] == -8
    out = p["outputs"][0]
    assert out["sends"][0]["coefficient"] == -0.5 and not out["mute"] and out["bypass"]
    token = f.wait()["expect"]
    children = [
        f.start(*f.base, op, rack, "--edit", "--expect", token, "--json")
        for op in ["rack-stop", "rack-restart"]
    ]
    assert sorted(c.wait(3) for c in children) == [0, 3]
    assert f.read()["revision"] == 4
    f.stop()
    print(
        "PASS typed gain, send, mute and bypass, safety retained, conflicting clients serialised"
    )


def crashes(f):
    for point, events in [
        ("before-publication", []),
        ("before-dispatch", []),
        ("during-apply", ["dispatch"]),
        ("before-ack", ["dispatch", "applied"]),
    ]:
        start = f.log.tell()
        f.launch(SHOAL_INTERRUPT=point)
        f.update("rack-restart", rack)
        old = f.read()
        ticket = f.wait()["expect"]
        f.update(
            "rack-commit", change(-12 - old["revision"]), expect=ticket, allow=(4,)
        )
        assert f.p.wait(3) == 72
        rows = [
            json.loads(line)
            for line in Path(f.log.name).read_bytes()[start:].splitlines()
            if line.startswith(b"{")
        ]
        assert [r["event"] for r in rows] == events, rows
        disk = f.read()
        if point == "before-publication":
            assert disk == old
        else:
            assert disk["revision"] == old["revision"] + 1
            assert (
                disk["racks"][0]["plan"]["outputs"][0]["trim_db"]
                == -12 - old["revision"]
            )
        assert all(
            r["definition"] == disk["racks"][0] and r["revision"] == disk["revision"]
            for r in rows
        )
        f.launch()
        assert f.call("result", ticket)["code"] == 1
        r = head(f.call("rack-preview"))
        assert (
            r["committed"] == disk["racks"][0]
            and r["state"] == "stopped"
            and r["model_ack"] is None
        )
        f.stop()
        print(
            "PASS",
            point,
            "revision",
            disk["revision"],
            events,
            "unknown ticket, stopped on reopen",
        )


def failures(f):
    for i, point in enumerate(["apply", "ack"]):
        f.launch(SHOAL_MODEL_FAILURE=point)
        f.update("rack-restart", rack)
        t = f.update("rack-commit", change(-10 - i))["id"]
        assert f.call("result", t)["outcome"] == ["failed", "unknown"][i]
        r = head(f.wait())
        assert (
            r["state"] == "review"
            and r["safety_mute"]
            and (r["model_ack"] is None) == bool(i)
        )
        assert f.read()["racks"][0] == r["committed"]
        if not i:
            assert r["model_ack"]["target"]["plan"]["outputs"][0]["trim_db"] == -6
        f.update("rack-restart", rack, allow=(2,))
        f.update("rack-recover", rack)
        assert head(f.wait())["generation"] > r["generation"]
        f.stop()
    f.launch()
    f.update("rack-restart", rack)
    before = f.read()
    ack = head(f.wait())["model_ack"]
    backup = f.session.with_suffix(".previous.json")
    backup.unlink()
    backup.mkdir()
    f.update("rack-commit", change(-22), allow=(4,))
    s = f.call("status", allow=(4,))
    assert s["fault"] and f.read() == before and head(s)["model_ack"] == ack
    f.update("rack-stop", rack, expect=s["expect"], allow=(4,))
    f.p.kill()
    print("PASS apply failure, lost ack, explicit recovery, failed save freeze")


def limits(f):
    start = f.launch()
    saved = f.session.read_bytes()
    sock = next((f.root / "shoal").glob("*.sock"))
    frame = start["limits"]["frame"]

    def send(payload):
        with socket.socket(socket.AF_UNIX) as stream:
            stream.settimeout(8)
            stream.connect(str(sock))
            stream.sendall(payload)
            return json.loads(stream.makefile("rb").readline())

    assert send(b"x" * (frame + 1))["code"] == 2
    draft = f.read()
    draft["bookmarks"] = [
        dict(name=str(i) + "x" * 4000, view=doc["bookmarks"][0]["view"])
        for i in range(1018)
    ]
    msg = dict(
        version=1,
        remote=str(f.socket),
        session="model",
        op="layout",
        release=False,
        edit=True,
        expect=start["expect"],
    )

    def payload():
        msg["argument"] = json.dumps(draft, separators=(",", ":"))
        return json.dumps(msg, separators=(",", ":")).encode() + b"\n"

    data = payload()
    assert len(data) < frame
    reply = send(data)
    assert reply["code"] == 2 and "frame budget" in reply["message"], (len(data), reply)
    assert f.session.read_bytes() == saved and f.wait()["expect"] == start["expect"]
    print(
        "PASS oversized request and combined snapshot refused, request bytes", len(data)
    )
    f.stop()
    # Exercise the normal CLI sequence checker with a controlled gap.
    with socket.socket(socket.AF_UNIX) as server:
        server.bind(str(sock))
        server.listen()
        cli = f.start(*f.base, "watch", "--json")
        server.settimeout(3)
        conn, _ = server.accept()
        with conn:
            assert conn.recv(4096)
            conn.sendall(
                b"".join(
                    json.dumps(dict(start, sequence=i)).encode() + b"\n"
                    for i in [10, 12]
                )
            )
            cli.stdout.read()
            assert cli.wait(3) == 3
    sock.unlink()
    t = time.monotonic()
    current = f.launch()
    assert (
        current["racks"] == start["racks"]
        and current["routes"] == start["routes"]
        and elapsed(t) < 5000
    )
    print("PASS forced gap and full model resync ms", elapsed(t))
    f.stop()


def saturation(f):
    from copy import deepcopy

    cap = f.launch()["limits"]["adjustments"]
    ids = []
    clients = []
    for i in range(cap + 1):
        d = deepcopy(mono)
        d["plan"]["id"] = key = f"00000000-1111-4444-8888-{i:012x}"
        ids.append(key)
        f.update("rack-create", json.dumps(d))
        f.update("rack-restart", key)
        change_arg = change(-4, addr=dict(address, rack=key))
        if i == cap:
            assert (
                "capacity" in f.update("rack-adjust", change_arg, allow=(2,))["message"]
            )
        else:
            p = f.start(
                *f.base,
                "rack-adjust",
                change_arg,
                "--edit",
                "--expect",
                f.wait()["expect"],
                "--json",
            )
            assert json.loads(p.stdout.readline())["code"] == 0
            clients.append(p)
    before = f.session.read_bytes()
    assert all(r["safety_mute"] for r in f.wait()["racks"])
    for key, p in zip(ids, clients):
        f.update("rack-stop", key)
        assert p.wait(3) == 0
    assert f.session.read_bytes() == before
    print("PASS saturated adjustments, safety mute and stop", f.wait()["limits"])
    f.stop()


def uncertain(f):
    f.launch(SHOAL_MODEL_FAILURE="durability")
    f.update("rack-restart", rack)
    old = f.read()
    f.update("rack-commit", change(-13), allow=(4,))
    frozen = f.call("status", allow=(4,))
    assert "Durability unknown" in frozen["fault"]
    assert (
        f.read()["revision"] == old["revision"] + 1
        and head(frozen)["model_ack"]["revision"] == old["revision"]
    )
    f.update("rack-commit", change(-15), expect=frozen["expect"], allow=(4,))
    f.p.kill()
    f.p.wait(3)
    assert b'"event":"dispatch"' not in Path(f.log.name).read_bytes()
    s = f.launch()
    assert (
        head(s)["committed"] == f.read()["racks"][0] and head(s)["state"] == "stopped"
    )
    print("PASS uncertain publication froze writes, zero dispatch, explicit reopen")
    f.stop()


def pressure(f):
    s = f.launch()
    with socket.socket(socket.AF_UNIX) as stream:
        stream.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 1024)
        stream.connect(str(next((f.root / "shoal").glob("*.sock"))))
        stream.sendall(
            json.dumps(
                dict(
                    version=1,
                    remote=str(f.socket),
                    session="model",
                    op="watch",
                    release=False,
                )
            ).encode()
            + b"\n"
        )
        start = time.monotonic()
        for i in range(40):
            f.update("rack-restart", rack)
        busy = f.wait()
        assert head(busy)["generation"] == 40
        time.sleep(max(0, 30.1 - (time.monotonic() - start)))
        t = time.monotonic()
        current = f.wait()
        assert (
            current["racks"] == busy["racks"]
            and current["routes"] == busy["routes"]
            and current["revision"] == s["revision"]
        )
        assert elapsed(t) < 5000 and current["limits"]["disconnected_watchers"] > 0
        print(
            "PASS stall ms", elapsed(start), "resync ms", elapsed(t), current["limits"]
        )
    f.stop()


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Require assertions")
    for test in sys.argv[1:] or [
        "basic",
        "parameters",
        "crashes",
        "failures",
        "limits",
        "saturation",
        "uncertain",
        "pressure",
    ]:
        with ExitStack() as stack:
            globals()[test](Model(stack))
