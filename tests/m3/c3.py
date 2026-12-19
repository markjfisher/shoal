"""C3 real muted children. Non-silent diagnostic requires explicit --signal."""

from lab import Lab, ExitStack, by, clean, REMOTE
import argparse, json, os, signal, subprocess as sp, time
from pathlib import Path

CLI = Path(os.getenv("SHOAL_SERVICE_CLI", "target/debug/shoal")).resolve()
SOURCE = Path("tests/m3/sessions/studio.json")
DOC = json.loads(SOURCE.read_text())
IDS = [d["plan"]["id"] for d in DOC["racks"]]


def until(fn, timeout=3):
    end = time.monotonic() + timeout
    while not (v := fn()):
        assert time.monotonic() < end, "observation deadline"
        time.sleep(0.01)
    return v


class Fixture(Lab):
    def __init__(self, stack, n=256):
        super().__init__(stack, n)
        self.env["XDG_DATA_HOME"] = self.root / "data"
        self.run(CLI, "--import", SOURCE, "studio")
        self.file = self.root / "data/shoal/sessions/studio.json"
        self.before = self.file.read_bytes()
        self.base = [CLI, "--remote", self.root / REMOTE, "--session", "studio"]

    def launch(self, **env):
        self.env.update(env)
        self.manager = self.start(*self.base, "serve-muted", str(self.server.pid))
        for k in env:
            del self.env[k]
        self.ready()

    def call(self, *args, codes=(0, 1)):
        r = sp.run(
            [*self.base, *args, "--json"],
            env=self.env,
            timeout=4,
            capture_output=True,
            text=True,
        )
        assert r.returncode in codes, (r.returncode, r.stdout[:240], r.stderr)
        return json.loads(r.stdout)

    def ready(self):
        def live():
            assert self.manager.poll() is None
            v = self.call("status", codes=(0, 1, 4))
            if v.get("phase") == "Live":
                return v

        return until(live)

    def edit(self, *args, codes=(0,)):
        s = self.call("rack-preview")
        return self.call(*args, "--expect", s["expect"], "--edit", codes=codes)

    def rows(self):
        return self.ready()["muted_workers"]

    def first(self):
        return self.rows()[0]

    def bound(self):
        def inspect():
            rows = self.rows()
            assert not any(r["fault"] for r in rows), rows
            if all(r["state"] == "bound" for r in rows):
                return rows

        return until(inspect, 4)

    def activate(self):
        self.edit("activate")
        return self.bound()

    def shutdown(self):
        self.edit("stop", "--release")
        assert self.manager.wait(3) == 0
        assert self.file.read_bytes() == self.before

    def wire(self, b):
        oid = b["node"]["id"]
        self.nodes[5] = (
            oid,
            b["serial"],
            {
                (d, 0): (p[1]["id"], p[2])
                for d, p in zip(("input", "output"), b["ports"], strict=True)
            },
        )
        self.link(3, 5)
        self.link(5, 4)
        until(lambda: self.first()["callbacks"] > 2)


def resources(pids):
    return {
        str(pid): (
            sum(map(int, Path(f"/proc/{pid}/stat").read_text().split()[13:15])),
            int(
                next(
                    s
                    for s in Path(f"/proc/{pid}/status").read_text().splitlines()
                    if s.startswith("VmRSS:")
                ).split()[1]
            ),
        )
        for pid in pids
    }


def forced_mute(n):
    with ExitStack() as stack:
        f = Fixture(stack, n)
        doc = json.loads(f.before)
        plan = doc["racks"][0]["plan"]
        plan["outputs"][0].update(
            mute=False, bypass=True, dry_input=plan["inputs"][0]["port"]["id"]
        )
        f.file.write_text(json.dumps(doc))
        f.before = f.file.read_bytes()
        f.launch()
        target = f.activate()[0]
        f.spawn((3, 0, 1))
        f.spawn((4, 1, 0))
        f.wire(target["binding"])
        until(lambda: len(f.first()["links"]) == 2)
        f.edit("rack-stop", IDS[0], codes=(2,))
        result = f.measure(f"dry-target-muted-{n}", 1, {4: [0]})
        clean(result, 48000, n, 1)
        assert next(x for x in result["nodes"] if x["id"] == 4)["error"] == 0
        f.edit("rack-stop", IDS[0], "--release")
        until(lambda: not f.links())
        f.shutdown()
        for p in list(f.groups):
            f.close(p)


def diagnostic(n):
    with ExitStack() as stack:
        f = Fixture(stack, n)
        f.launch()
        f.activate()
        for spec in [(0, 0, 1), (1, 1, 0), (2, 1, 1), (3, 0, 1), (4, 1, 0)]:
            f.spawn(spec)
        f.link(0, 2)
        f.link(2, 1)
        for kind in ("kill", "stall", "callback"):
            for i in range(5):
                if kind != "kill" or i:
                    f.edit("rack-restart", IDS[0])
                target, *peers = f.bound()
                b = target["binding"]
                oid = b["node"]["id"]
                busy = kind == "callback" or i != 0
                if busy:
                    f.wire(b)
                rows = by(f.dump(), "Node")
                driver = rows[f.nodes[2][0]]["props"]["node.driver-id"]
                assert (rows[oid]["state"] == "running") == busy
                assert not busy or rows[oid]["props"]["node.driver-id"] == driver
                label = f"c3-{n}-{kind}-{i}"
                skipped = (
                    []
                    if busy
                    else [p for p, s in f.groups.items() if s[0][0] in (3, 4)]
                )
                duration = 1.35 if busy else 2.1
                pids = [f.manager.pid, target["pid"], *[r["pid"] for r in peers]]
                start = time.monotonic()
                baseline = resources(pids)
                ref = f.measure(
                    "clean-" + label, duration, {1: [101], 4: [0]}, skip=skipped
                )
                after = resources(pids)
                elapsed = time.monotonic() - start
                usage = {
                    pid: [
                        round(
                            100
                            * (ticks - baseline[pid][0])
                            / elapsed
                            / os.sysconf("SC_CLK_TCK"),
                            3,
                        ),
                        rss,
                    ]
                    for pid, (ticks, rss) in after.items()
                }
                clean(ref, 48000, n, duration)
                assert busy or f.first()["callbacks"] == 0
                links = f.links()
                keep = {k: v for k, v in links.items() if oid not in v[1:]}
                assert len(keep) == 2
                unrelated = {f.nodes[k][0] for k in (0, 1, 2)}
                incident = dict(
                    case=label,
                    busy=busy,
                    pid=target["pid"],
                    driver=driver,
                    manager=f.manager.pid,
                    clean_resources=usage,
                )
                f.cmd("a")

                def interrupt():
                    time.sleep(0.2)
                    before = f.first()
                    start = time.monotonic()
                    os.kill(
                        target["pid"],
                        dict(
                            kill=signal.SIGKILL,
                            stall=signal.SIGSTOP,
                            callback=signal.SIGUSR1,
                        )[kind],
                    )
                    if kind == "callback":
                        one = until(
                            lambda: (
                                r
                                if (r := f.first())["control"] > before["control"] + 1
                                else None
                            ),
                            0.4,
                        )
                        two = until(
                            lambda: (
                                r
                                if (r := f.first())["control"] > one["control"] + 1
                                else None
                            ),
                            0.4,
                        )
                        assert one["callbacks"] == two["callbacks"]
                        incident.update(
                            control=[one["control"], two["control"]],
                            callbacks=two["callbacks"],
                        )
                    r = until(lambda: (r if (r := f.first())["fault"] else None), 2)
                    incident.update(
                        fault=r["fault"],
                        detected_ms=round((time.monotonic() - start) * 1000, 2),
                    )
                    assert (
                        not r["binding"] and not Path(f'/proc/{target["pid"]}').exists()
                    )
                    until(lambda: oid not in by(f.dump(), "Node"))
                    incident["removed_ms"] = round((time.monotonic() - start) * 1000, 2)

                result = f.measure(
                    label,
                    duration,
                    {1: [101], 4: [0]},
                    interrupt,
                    skip=skipped,
                    masks={3: (0, 0), 4: (0, 0)},
                )
                print(json.dumps(incident), flush=True)
                survivor = [v for v in result["nodes"] if v["id"] in (0, 1, 2)]
                xruns = {
                    k: v
                    for k, v in result["xruns"].items()
                    if k in unrelated or k == driver
                }
                assert len(survivor) == 3 and f.links() == keep
                clean(
                    dict(result, nodes=survivor, xruns=xruns, link_changes=0),
                    48000,
                    n,
                    duration,
                )
                assert all(v["driver"] == driver for v in survivor)
                assert not any(v["bad"] for v in result["nodes"])
                assert all(
                    v["error"] == 0
                    for run in (ref, result)
                    for v in run["nodes"]
                    if v["id"] == 4
                )
                assert incident["detected_ms"] < 2000 and incident["removed_ms"] < 5000
                if kind != "kill":
                    assert (
                        incident["fault"]
                        == {
                            "stall": "Control watchdog",
                            "callback": "Callback watchdog",
                        }[kind]
                    )
                assert [p["binding"] for p in peers] == [
                    p["binding"] for p in f.rows()[1:]
                ]
                events = [e for e in f.cmd("a") if e[2] in ("Node", "Port", "Link")]
                assert not any(op == "+" for op, _, _ in events)
                assert {
                    k for _, k, t in events if t == "Link"
                } == links.keys() - keep.keys()
        f.shutdown()
        for p in list(f.groups):
            f.close(p)


def verify(f, rows):
    dump = f.dump()
    for row, d in zip(rows, DOC["racks"], strict=True):
        plan = d["plan"]
        assert (
            row["id"] == plan["id"]
            and row["safety_mute"]
            and not row["render_permitted"]
        )
        b = row["binding"]
        node = b["node"]["id"]
        props = by(dump, "Node")[node]["props"]
        assert props["media.class"] == "Filter" and props["node.autoconnect"] is False
        assert props["object.serial"] == b["serial"]
        assert props["node.name"] == f'shoal-{json.loads(f.before)["uuid"]}-{row["id"]}'
        assert (
            int(
                by(dump, "Client")[props["client.id"]]["props"][
                    "application.process.id"
                ]
            )
            == row["pid"]
        )
        want = [
            (direction, i, p["port"])
            for direction in ("input", "output")
            for i, p in enumerate(plan[direction + "s"])
        ]
        actual = {
            k: v for k, v in by(dump, "Port").items() if v["props"]["node.id"] == node
        }
        assert len(actual) == len(want)
        for (key, token, serial), (direction, i, p) in zip(
            b["ports"], want, strict=True
        ):
            pin = actual[token["id"]]
            meta = pin["props"]
            assert key == p["id"] and serial == meta["object.serial"]
            assert pin["direction"] == direction and meta["port.id"] == i
            assert meta["port.name"] == "port-" + key.replace("-", "")
            assert (
                meta.get("audio.channel") == p["channel"]
                and meta["format.dsp"] == "32 bit float mono audio"
            )


def children(f):
    return (
        Path(f"/proc/{f.manager.pid}/task/{f.manager.pid}/children").read_text().split()
    )


def management():
    with ExitStack() as stack:
        f = Fixture(stack)
        wrong = f.call("serve-muted", str(os.getpid()), codes=(4,))
        assert "mismatch" in wrong["message"]
        f.launch()
        s = f.ready()
        assert not children(f)
        f.call("activate", "--expect", s["expect"], "--edit", codes=(3,))
        f.call("activate", "--expect", s["expect"], codes=(2,))
        assert not children(f)
        initial = f.activate()
        verify(f, initial)
        keep = [r["binding"] for r in initial]
        assert len(children(f)) == 3
        f.cmd("a")
        for _ in range(10):
            assert [r["binding"] for r in f.activate()] == keep
        assert not [e for e in f.cmd("a") if e[2] != "Client"]
        assert not f.links()
        time.sleep(2.1)
        assert all(not r["callbacks"] and r["control"] > 20 for r in f.bound())
        print(
            "PASS private identity and explicit preview, 3 filters, 11 ports, 10 unchanged activations and idle",
            flush=True,
        )
        first = initial[0]
        os.kill(first["pid"], signal.SIGKILL)
        until(lambda: f.first()["fault"])
        until(lambda: first["binding"]["node"]["id"] not in by(f.dump(), "Node"))
        f.edit("activate")
        assert f.first()["state"] == "quarantined"
        f.edit("rack-restart", IDS[0])
        restored = f.bound()
        verify(f, restored)
        assert (
            restored[0]["generation"] > first["generation"]
            and restored[0]["binding"] != first["binding"]
        )
        assert [r["binding"] for r in restored[1:]] == keep[1:]
        print(
            "PASS explicit restart, old → new",
            first["binding"]["node"],
            restored[0]["binding"]["node"],
        )
        f.edit("rack-stop", IDS[0])
        f.shutdown()


def malformed():
    for var in ("SHOAL_EARLY_EXIT", "SHOAL_STALE", "SHOAL_REORDER", "SHOAL_PARTIAL"):
        with ExitStack() as stack:
            f = Fixture(stack)
            f.launch(**{var: "1"})
            f.edit("rack-restart", IDS[1])
            until(lambda: f.rows()[1]["fault"], 4)
            row = f.rows()[1]
            assert not row["binding"] and not f.links() and not children(f)
            print("PASS", var, row["fault"])
            f.shutdown()


def collision():
    import socket

    with ExitStack() as stack:
        f = Fixture(stack)
        f.launch()
        row = f.activate()[0]
        node = by(f.dump(), "Node")[row["binding"]["node"]["id"]]["props"]
        # Independent client copies the real node properties and declaration.
        manager, child = socket.socketpair()
        stack.callback(manager.close)
        stack.callback(child.close)
        core = stack.enter_context(socket.socket(socket.AF_UNIX))
        core.connect(str(f.root / REMOTE))
        manager.sendall(node["media.name"].encode())
        args = [
            CLI.with_name("shoal-muted"),
            str(os.getpid()),
            str(f.server.pid),
            node["node.name"],
            node["node.description"],
            node["media.name"],
        ]
        for d in ("input", "output"):
            args.extend(
                (
                    d,
                    "port-"
                    + DOC["racks"][0]["plan"][d + "s"][0]["port"]["id"].replace(
                        "-", ""
                    ),
                    "",
                )
            )
        copy = stack.enter_context(sp.Popen(args, env=f.env, stdin=child, stdout=core))
        stack.callback(copy.kill)
        until(lambda: f.first()["fault"])
        assert copy.poll() is None and f.first()["binding"] is None and not f.links()
        assert "collision" in f.first()["fault"]
        assert "Occupied" in f.edit("rack-restart", IDS[0], codes=(2,))["message"]
        copy.kill()
        copy.wait(3)
        f.shutdown()
        print(
            "PASS copied declaration and launch properties quarantined, foreign node untouched"
        )


def parent_death():
    with ExitStack() as stack:
        f = Fixture(stack)
        f.launch()
        rows = f.activate()
        f.spawn((3, 0, 1))
        f.spawn((4, 1, 0))
        f.wire(rows[0]["binding"])
        until(lambda: len(f.first()["links"]) == 2)
        f.edit("rack-stop", IDS[0], codes=(2,))
        f.edit("stop", codes=(2,))
        os.kill(rows[1]["pid"], signal.SIGSTOP)
        start = time.monotonic()
        f.manager.kill()
        assert f.manager.wait(3) == -signal.SIGKILL
        until(lambda: all(not Path(f'/proc/{r["pid"]}').exists() for r in rows))
        until(
            lambda: not f.links()
            and all(
                r["binding"]["node"]["id"] not in by(f.dump(), "Node") for r in rows
            )
        )
        elapsed = time.monotonic() - start
        assert elapsed <= 5 and f.file.read_bytes() == f.before
        print(
            "PASS manager death active + SIGSTOP + idle, no children, nodes or links ms",
            round(elapsed * 1000, 2),
        )


def server_loss():
    with ExitStack() as stack:
        f = Fixture(stack)
        f.launch()
        rows = f.activate()
        f.server.kill()
        assert f.manager.wait(5) == 4
        assert all(not Path(f'/proc/{r["pid"]}').exists() for r in rows)
        assert f.before == f.file.read_bytes()
        print("PASS fixture loss, no reconnection or surviving children")


def gui():
    import sys

    sys.path.insert(0, str(Path("tests/m1").resolve()))
    from patch import Panel, f as qa, it

    with ExitStack() as stack:
        f = Fixture(stack)
        f.launch()
        rows = f.activate()
        screen = qa.display(stack)
        it.CLI = CLI
        it.OUT = Path("target/c3")
        it.OUT.mkdir(exist_ok=True)
        dump = f.dump()
        d = Panel(
            f.start,
            screen,
            f.env,
            f.root / REMOTE,
            expected=[len(by(dump, "Node")), len(by(dump, "Port")), 0],
        )
        assert not d.view["patching"]
        d.send("fit")
        assert all(str(r["binding"]["node"]["id"]) in d.view["positions"] for r in rows)
        d.capture("muted")
        d.close()
        verify(f, rows)
        f.shutdown()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--signal", action="store_true")
    parser.add_argument("--gui", action="store_true")
    args = parser.parse_args()
    if args.signal:
        for n in (1024, 256):
            forced_mute(n)
            diagnostic(n)
    elif args.gui:
        gui()
    else:
        management()
        collision()
        malformed()
        parent_death()
        server_loss()
