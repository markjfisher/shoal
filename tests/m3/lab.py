"""Only the validated M0 server. No fallback to a session or desktop."""

from contextlib import ExitStack
from pathlib import Path
import json, os, runpy, select, time

if not __debug__:
    raise SystemExit("Tests require Python assertions")

m0 = runpy.run_path("tests/m0/check.py")
REMOTE = m0["REMOTE"]


def ask(p, line, timeout=3):
    p.stdin.write((line + "\n").encode())
    p.stdin.flush()
    assert select.select([p.stdout], [], [], timeout)[0], (line, p.pid)
    data = p.stdout.readline()
    assert data, (line, p.poll())
    return json.loads(data)


def by(rows, kind):
    return {o["id"]: o["info"] for o in rows if o["type"].endswith(":" + kind)}


class Lab:
    def __init__(self, stack, n=1024, *, private_build=None, audit_cycles=False,
                 initial_256=False, swap_sources=False):
        (
            self.server,
            self.cmd,
            self.run,
            self.start,
            self.dump,
            self.root,
            self.env,
            _,
        ) = m0["fixture"](stack, audio=True, private_build=private_build, audit_cycles=audit_cycles,
                         initial_256=initial_256, swap_sources=swap_sources)
        self.host = Path("target/m3b/host").resolve()
        self.nodes = {}
        self.groups = {}
        self.n = n
        self.setclock("quantum", n)
        self.rate = 48000

    def setclock(self, key, value):
        self.run(
            "pw-metadata",
            "-r",
            REMOTE,
            "-n",
            "settings",
            "0",
            "clock.force-" + key,
            str(value),
        )
        time.sleep(0.08)

    def spawn(self, *spec):
        p = self.start(self.host, str(self.rate), *["%d:%d:%d" % x for x in spec])
        for _ in range(80):
            ids = ask(p, "b")
            if all(x[0] != 4294967295 for x in ids):
                break
            time.sleep(0.01)
        rows = self.dump()
        for (i, ni, no), (oid, _) in zip(spec, ids, strict=True):
            props = by(rows, "Node")[oid]["props"]
            assert props["node.autoconnect"] is False
            assert props["node.name"] == f"shoal-b-{i}" and props["media.class"] == (
                "Filter" if "SHOAL_GENERIC_FILTER" in self.env else "Audio/Filter"
            )
            client = by(rows, "Client")[props["client.id"]]["props"]
            assert int(client["application.process.id"]) == p.pid, client
            ports = {}
            for k, v in by(rows, "Port").items():
                b = v["props"]
                if b["node.id"] == oid:
                    assert b["format.dsp"] == "32 bit float mono audio"
                    key = (v["direction"], b["port.name"])
                    assert key not in ports
                    ports[key] = (k, b["object.serial"])
            want = {
                (direction, f"port-{(i<<32)+base+j:032x}"): (direction, j)
                for direction, base, num in [("input", 1, ni), ("output", 101, no)]
                for j in range(num)
            }
            assert ports.keys() == want.keys(), (ports, want)
            self.nodes[i] = (
                oid,
                props["object.serial"],
                {want[k]: v for k, v in ports.items()},
            )
        self.groups[p] = spec
        return p

    def link(self, a, b, x=0, y=0):
        args = [
            str(self.nodes[k][2][d, j][0])
            for k, d, j in [(a, "output", x), (b, "input", y)]
        ]
        self.run("pw-link", "-r", REMOTE, *args)

    def links(self):
        return {
            k: (v["props"]["object.serial"], v["output-node-id"], v["input-node-id"])
            for k, v in by(self.dump(), "Link").items()
        }

    def xruns(self):
        result = {}
        for _, oid, count in self.cmd("X"):
            result[oid] = result.get(oid, 0) + int(count)
        return result

    def close(self, p):
        self.groups.pop(p)
        if p.poll() is None:
            p.stdin.write(b"q\n")
            p.stdin.flush()
            assert p.wait(3) == 0
        time.sleep(0.035)

    def measure(self, label, seconds, codes, action=None, skip=(), masks=None):
        """One row per endpoint. Codes use one-based source plus 100 per
        rack, zero for silence and 301 for a disappearing processed path.
        Explicit masks cover intentionally disconnected ports. skip excludes
        workers whose counters cannot be read after a forced termination.
        """
        time.sleep(0.18)
        before = self.xruns()
        links = self.links()
        procs = [p for p in self.groups if p not in skip]
        pids = [self.server] + procs
        cpu = lambda p: sum(
            map(int, Path(f"/proc/{p.pid}/stat").read_text().split()[13:15])
        )
        rss = lambda p: int(
            next(
                s
                for s in Path(f"/proc/{p.pid}/status").read_text().splitlines()
                if s.startswith("VmRSS:")
            ).split()[1]
        )
        baseline = list(map(cpu, pids))
        t = time.monotonic()
        for p in procs:
            i, ni, no = self.groups[p][0]
            mask = (1 << ni) - 1
            out = (1 << no) - 1
            if len(self.groups[p]) > 1:
                if masks:
                    pairs = [
                        masks.get(k, ((1 << x) - 1, (1 << y) - 1))
                        for k, x, y in self.groups[p]
                    ]
                    ask(p, "s* " + " ".join(str(v) for pair in pairs for v in pair))
                    continue
                mask = out = 65535
            if masks and i in masks:
                mask, out = masks[i]
            args = codes.get(i, [])
            ask(p, "s " + " ".join(map(str, [mask, out, *args])))
        if action:
            action()
        time.sleep(max(0, t + seconds + 0.08 - time.monotonic()))
        rows = []
        for p in procs:
            rows.extend(ask(p, "e"))
        elapsed = time.monotonic() - t
        resources = {
            str(p.pid): [
                round((cpu(p) - base) * 100 / os.sysconf("SC_CLK_TCK") / elapsed, 3),
                rss(p),
            ]
            for p, base in zip(pids, baseline)
        }
        after = self.xruns()
        result = dict(
            label=label,
            elapsed=round(elapsed, 4),
            nodes=rows,
            resources=resources,
            groups={str(p.pid): [i for i, _, _ in self.groups[p]] for p in procs},
            xruns={
                k: v - before.get(k, 0)
                for k, v in after.items()
                if v != before.get(k, 0)
            },
            bindings={
                i: self.nodes[i][:2]
                for i, _, _ in sum((self.groups[p] for p in procs), ())
            },
            link_changes=len(set(links.items()) ^ set(self.links().items())),
        )
        print(json.dumps(result), flush=True)
        return result


def clean(r, rate, n, seconds=0):
    assert not r["xruns"] and not r["link_changes"], (r["xruns"], r["link_changes"])
    for row in r["nodes"]:
        assert (
            (row["rate"], row["n"]) == (rate, n)
            and row["samples"] >= seconds * rate
            and row["samples"] == n * row["blocks"]
        ), row["id"]
        assert not any(
            row[k] for k in ["bad", "missing", "gaps", "changes", "late", "faults"]
        ), row["id"]
    assert len({v["driver"] for v in r["nodes"]}) == 1
