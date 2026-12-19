"""Injected buffer faults, deliberate oracle errors and real clock changes."""

from lab import Lab, ExitStack, clean, ask
import time


def run():
    with ExitStack() as stack:
        f = Lab(stack, 1024)
        src = f.spawn((0, 0, 2))
        f.spawn((1, 2, 0))

        def bind():
            p = f.spawn((2, 2, 2))
            for j in range(2):
                f.link(0, 2, j, j)
                f.link(2, 1, j, j)
            return p

        def good(label):
            r = f.measure(label, 0.35, {1: [101, 102]})
            clean(r, f.rate, f.n, 0.35)

        def silent(label):
            r = f.measure(label, 0.35, {1: [0, 0]})
            node = r["nodes"][2]
            assert node["faults"] == node["blocks"] > 0
            # Require healthy source and receiver, exact silence on both channels.
            assert r["nodes"][1]["error"] == 0
            clean(dict(r, nodes=r["nodes"][:2]), f.rate, f.n, 0.35)

        p = bind()
        good("before-change")
        f.setclock("quantum", 256)
        f.n = 256
        good("live-quantum")
        for i, kind in [(3, "swap"), (4, "drop"), (5, "offset")]:

            def corrupt():
                time.sleep(0.08)
                ask(src, f"i{i}")
                time.sleep(0.035)
                ask(src, "i0")

            r = f.measure("oracle-" + kind, 0.28, {1: [101, 102]}, corrupt)
            assert r["nodes"][1]["bad"] > 0
        good("recovered-oracle")
        for i, kind in [(1, "missing"), (2, "oversize")]:
            ask(p, f"i{i}")
            time.sleep(0.06)
            ask(p, "i0")
            silent(kind)
            f.close(p)
            p = bind()
            good("fresh-" + kind)
        f.setclock("rate", 44100)
        f.rate = 44100
        silent("changed-rate")
        f.close(p)
        bind()
        good("fresh-rate")
        for p in list(f.groups):
            f.close(p)


if __name__ == "__main__":
    run()
