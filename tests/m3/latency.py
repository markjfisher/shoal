"""Measure signed impulse arrival on four synchronous paths together."""

from lab import Lab, ExitStack, clean, by
import time, json


def run(n, local, *, probe=None, matched=False):
    with ExitStack() as stack:
        f = Lab(stack, n, initial_256=matched and n == 256)
        f.env["SHOAL_PROBE_STAMPS"] = "1"
        if probe:
            assert n == 256
            f.env["SHOAL_TRACE"] = "1"
        f.spawn((0, 0, 1))
        for i in (1, 6, 7, 8):
            f.spawn((i, 1, 0))
        racks = [(i, 1, 1) for i in range(2, 6)]
        if local:
            f.spawn(*racks)
        else:
            for r in racks:
                f.spawn(r)
        f.link(0, 1)
        f.link(0, 2)
        f.link(2, 6)
        f.link(0, 3)
        f.link(3, 4)
        f.link(4, 7)
        f.link(0, 5)
        f.link(5, 8)
        time.sleep(0.25)
        rows = f.dump()
        ports = by(rows, "Port")
        assert len(f.links()) == 8
        for oid, _, keys in f.nodes.values():
            node = by(rows, "Node")[oid]
            assert not node["params"]["ProcessLatency"]
            assert not node["props"].get("node.async")
            for k, _ in keys.values():
                latency = ports[k]["params"]["Latency"]
                assert latency and all(
                    not value
                    for item in latency
                    for key, value in item.items()
                    if key != "direction"
                ), latency
        assert all(
            v["state"] == "active" and not v["props"].get("link.async")
            for v in by(rows, "Link").values()
        )
        label = f"latency-{'local' if local else 'child'}-{n}"
        codes = {1: [1], 6: [101], 7: [201], 8: [101]}
        if probe:
            probe(f, label, codes)
            for p in list(f.groups):
                f.close(p)
            return
        r = f.measure(label, 9, codes)
        source = dict(r["nodes"][0]["stamps"])
        sinks = r["nodes"][1:5]
        common = sorted(set(source).intersection(*(dict(x["stamps"]) for x in sinks)))[
            :100
        ]
        assert len(common) == 100
        delays = []
        wall = []
        for sink in sinks:
            first = ((sink["first"] + 4095) // 4096) * 4096
            times = sink["markers"][0]
            assert len(times) >= 100
            delays.append([times[k] - first - k * 4096 for k in range(100)])
            received = dict(sink["stamps"])
            elapsed = sorted(received[k] - source[k] for k in common)
            assert elapsed[0] > 0
            wall.append([(elapsed[49] + elapsed[50]) / 2, elapsed[94], elapsed[-1]])
        skew = max(abs(a - b) for a, b in zip(delays[1], delays[3]))
        print(
            json.dumps(
                dict(
                    path=label,
                    skew=skew,
                    wall_ns_p50_p95_max=wall,
                    first_p50_p95_max=[
                        [
                            v[0],
                            (sorted(v)[49] + sorted(v)[50]) / 2,
                            sorted(v)[94],
                            max(v),
                        ]
                        for v in delays
                    ],
                    advertised=0,
                )
            ),
            flush=True,
        )
        assert not skew and not any(map(any, delays))
        clean(r, 48000, n)
        for p in list(f.groups):
            f.close(p)


if __name__ == "__main__":
    for n in (1024, 256):
        for local in (True, False):
            run(n, local)
