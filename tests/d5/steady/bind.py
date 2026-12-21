"""No-link burst registration. Every worker must bind in its first generation."""

from matrix import ExitStack, document, live
import management

for n in (1024, 256):
    for i in range(3):
        with ExitStack() as stack:
            f = live.Live(stack, n, False, initial_256=n == 256, document=document())
            s = f.wait(
                lambda s: all(w.get("native") for w in s["muted_workers"]), timeout=5
            )
            assert len(s["muted_workers"]) == 9 and not f.links()
            assert sorted(w["generation"] for w in s["muted_workers"]) == list(
                range(1, 10)
            )
            assert all(
                w["state"] == "bound" and not w["native"]["samples"] and not w["fault"]
                for w in s["muted_workers"]
            )
            f.stop()
            print(n, i, "nine bound, zero links or samples")
with ExitStack() as stack:
    management.check(stack)
