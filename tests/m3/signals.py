"""Clock-indexed live matrix and latency comparisons."""

from lab import Lab, ExitStack, clean, ask
import sys, time


def streams(n, seconds, mode, *, matched=False):
    assert mode in ("direct", "local", "child") and n in (1024, 256, 128, 64)
    assert 0 < seconds <= (65536 * n / 48000) - 1
    with ExitStack() as stack:
        f = Lab(stack, n, initial_256=matched and n == 256)
        f.spawn((0, 0, 15))
        f.spawn((1, 15, 0))
        racks = [(j + 2, w, w) for j, w in enumerate([1] * 3 + [2] * 6)]
        if mode == "local":
            workers = [f.spawn(*racks)]
        elif mode == "child":
            workers = [f.spawn(x) for x in racks]
        else:
            workers = []
        c = 0
        for i, w, _ in racks:
            for j in range(w):
                if workers:
                    f.link(0, i, c, j)
                    f.link(i, 1, j, c)
                else:
                    f.link(0, 1, c, c)
                c += 1
        time.sleep(0.25)
        assert len(f.links()) == (30 if workers else 15)

        def edit():
            for p in workers:
                assert not any(ask(p, "p"))
            time.sleep(0.12)
            for p in workers:
                assert all(x == 1 for x in ask(p, "c"))

        r = f.measure(
            f"{mode}-{n}",
            seconds,
            {1: [i + (100 if workers else 0) for i in range(1, 16)]},
            edit if workers else None,
        )
        for p in list(f.groups):
            f.close(p)
        clean(r, 48000, n, seconds)


if __name__ == "__main__":
    streams(int(sys.argv[1]), float(sys.argv[2]), sys.argv[3])
