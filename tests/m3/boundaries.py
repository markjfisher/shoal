"""Policy and native boundary churn on the private driver."""

from lab import Lab, ExitStack, clean, ask, by, REMOTE
import random, time, json
from collections import Counter


def defaults(rows):
    return [
        m
        for o in rows
        if o["type"].endswith(":Metadata")
        for m in o.get("metadata", [])
        if m["key"].startswith("default.")
    ]


def policy(f):
    f.env["GIO_USE_VFS"] = "local"
    bus = f.start("dbus-daemon", "--session", "--nofork", "--print-address=1")
    f.env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().decode().strip()
    with (f.root / "policy.log").open("wb") as log:
        w = f.start("wireplumber", "-p", "policy", stderr=log)
    time.sleep(1)
    assert w.poll() is None and any(
        r["props"].get("application.name") == "WirePlumber (policy)"
        for r in by(f.dump(), "Client").values()
    )
    return w


def run(wp, cycles=20, generic=False):
    with ExitStack() as stack:
        f = Lab(stack, 256)
        if generic:
            f.env["SHOAL_GENERIC_FILTER"] = "1"
        w = policy(f) if wp else None
        startup = (f.root / "policy.log").read_text().splitlines() if wp else []
        base = defaults(f.dump())
        initial = f.links()
        f.cmd("a")
        for spec in [(0, 0, 6), (1, 8, 0), (2, 1, 1), (3, 2, 2), (4, 3, 5)]:
            f.spawn(spec)
        time.sleep(0.18)
        events = lambda: Counter(
            (op, t)
            for op, _, t in f.cmd("a")
            if t in ("Port", "Node", "Link", "Device")
        )
        assert events() == {("+", "Node"): 5, ("+", "Port"): 28}
        rng = random.Random(814)

        def verify(running):
            rows = f.dump()
            assert defaults(rows) == base
            for i, (oid, serial, ports) in f.nodes.items():
                node = by(rows, "Node")[oid]
                assert node["props"]["object.serial"] == serial
                assert (node["state"] == "running") == running, (i, node["state"])
                for (d, j), (pid, s) in ports.items():
                    info = by(rows, "Port")[pid]
                    assert (
                        info["props"]["object.serial"] == s and info["direction"] == d
                    )
                    assert (
                        info["props"]["port.name"]
                        == f"port-{(i<<32)+(101 if d=='output' else 1)+j:032x}"
                    )

        verify(False)
        for k in range(cycles):
            edges = [
                (0, 2, 0, 0),
                (0, 3, 1, 0),
                (0, 3, 2, 1),
                (0, 4, 3, 0),
                (0, 4, 5, 2),
                (2, 1, 0, 0),
                (3, 1, 0, 1),
                (3, 1, 1, 2),
            ] + [(4, 1, j, j + 3) for j in range(5)]
            if k % 2:
                edges.append((0, 4, 4, 1))
            rng.shuffle(edges)
            for edge in edges:
                f.link(*edge)
            time.sleep(0.05)
            verify(True)
            ids = list(f.links().keys() - initial.keys())
            assert len(ids) == len(edges)
            result = f.measure(
                f"cycle-{wp}-{generic}-{k}",
                0.04,
                {1: [101, 102, 103, 104, 105 if k % 2 else 0, 106, 0, 0]},
                masks={} if k % 2 else {0: (0, 47), 4: (5, 31)},
            )
            clean(result, 48000, 256)
            rng.shuffle(ids)
            for oid in ids:
                f.run("pw-link", "-r", REMOTE, "-d", str(oid))
            time.sleep(0.09)
            verify(False)
            assert f.links() == initial
            activity = events()
            assert activity == {
                ("+", "Link"): len(edges),
                ("-", "Link"): len(edges),
            }, activity
            idle = [ask(p, "b") for p in f.groups]
            time.sleep(0.06)
            assert idle == [ask(p, "b") for p in f.groups]
        for p in list(f.groups):
            f.close(p)
        assert events() == {("-", "Node"): 5, ("-", "Port"): 28}
        assert not w or w.poll() is None
        print(
            json.dumps(
                dict(
                    policy=wp,
                    generic=generic,
                    cycles=cycles,
                    defaults=base,
                    existing_links=len(initial),
                    startup_lines=len(startup),
                    policy_log=(
                        (f.root / "policy.log").read_text().splitlines() if wp else []
                    ),
                )
            )
        )


if __name__ == "__main__":
    run(False)
    run(True)
    run(True, generic=True)
