"""Real Shoal temporary patching through an isolated generic Filter."""

import sys
from pathlib import Path
import time, json
from lab import Lab, ExitStack, by, clean, REMOTE
from boundaries import policy, defaults

sys.path.insert(0, str(Path("tests/m1").resolve()))
from patch import Panel, f, it


def run():
    with ExitStack() as stack:
        lab = Lab(stack, 256)
        lab.env["SHOAL_GENERIC_FILTER"] = "1"
        w = policy(lab)
        before = defaults(lab.dump())
        for spec in [(0, 0, 1), (2, 1, 1), (1, 1, 0)]:
            lab.spawn(spec)
        time.sleep(0.25)
        screen = f.display(stack)
        it.OUT = Path("target/m3b")
        ids = {k: v[0] for k, v in lab.nodes.items()}
        rows = lab.dump()
        assert not lab.links()
        path = lab.root / REMOTE

        def inventory():
            return json.loads(lab.run(it.CLI, "--remote", path))["objects"]

        items = inventory()
        for i, (oid, serial, ports) in lab.nodes.items():
            node = next(v for v in items if v["type"] == "Node" and v["id"] == oid)
            assert node["serial"] == serial and node["class"] == "Filter"
            assert node["name"] == f"shoal-b-{i}"
            for (direction, j), (port, s) in ports.items():
                info = next(v for v in items if v["type"] == "Port" and v["id"] == port)
                assert info["node"] == oid and info["serial"] == s
                assert (
                    info["media"] == "audio"
                    and info["direction"] == direction
                    and info["name"]
                    == f'port-{(i<<32)+(101 if direction=="output" else 1)+j:032x}'
                )
                print("port", direction, info)
        d = Panel(
            lab.start,
            screen,
            lab.env,
            path,
            expected=[len(by(rows, "Node")), len(by(rows, "Port")), 0],
        )
        assert all(str(k) in d.view["positions"] for k in ids.values())
        d.enable()
        d.send("fit")
        expected = set()
        for a, b in [(0, 2), (2, 1)]:
            pair = (lab.nodes[a][2]["output", 0][0], lab.nodes[b][2]["input", 0][0])
            d.finish(
                d.drag(
                    d.point(ids[a], 362, 62), d.point(ids[b], 0, 62), expected=[pair]
                )
            )
            expected.add(pair)
            actual = by(lab.dump(), "Link")
            assert set(actual) == set(d.view["owned"])
            assert {
                (v["output-port-id"], v["input-port-id"]) for v in actual.values()
            } == expected
        # Bring the three synthetic nodes into a clear row for inspection.
        d.send("escape")
        d.send("fit")
        d.pointer("pan", (100, 870))
        d.pointer("move", (100, 700))
        d.pointer("end", (100, 700))
        for i, x in [(0, 245), (2, 765), (1, 1285)]:
            d.pointer("down", d.point(ids[i]))
            d.pointer("move", (x, 880))
            d.pointer("up", (x, 880))
            d.send("escape")
        d.click(d.point(ids[2]))
        d.send("frame")
        d.capture("generic")
        assert d.view["selected"] == [ids[2]] and len(d.view["owned"]) == 2
        print("verified", ids, sorted(expected))
        clean(lab.measure("generic-shoal", 1, {1: [101]}), 48000, 256, 1)
        d.close()
        assert not lab.links() and defaults(lab.dump()) == before and w.poll() is None
        for p in list(lab.groups):
            lab.close(p)
        print("PASS generic Filter")


if __name__ == "__main__":
    run()
