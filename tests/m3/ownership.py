"""Check instrumented native accesses and control-side plan reclamation."""

from lab import Lab, ExitStack, ask, clean
import subprocess as sp
import time, json


def run():
    with ExitStack() as stack:
        f = Lab(stack, 256)
        f.host = f.root / "checked"
        flags = sp.check_output(
            ["pkg-config", "--cflags", "--libs", "libpipewire-0.3"], text=True
        ).split()
        sp.run(
            [
                "cc",
                "-g",
                "-O1",
                "-Wall",
                "-Werror",
                "-fsanitize=address,undefined",
                "-fno-sanitize-recover=all",
                "-fno-omit-frame-pointer",
                "tests/m3/host.c",
                "target/m3b/bridge.a",
                *flags,
                "-lm",
                "-ldl",
                "-pthread",
                "-o",
                f.host,
            ],
            check=True,
        )
        f.spawn((0, 0, 2))
        f.spawn((1, 2, 0))
        p = f.spawn((2, 2, 2))
        for j in range(2):
            f.link(0, 2, j, j)
            f.link(2, 1, j, j)

        def swaps():
            total = 0
            assert ask(p, "c") == [0]
            # Two retirements block the next command until control drains.
            for k in range(25):
                for _ in range(4):
                    assert ask(p, "p") == [0]
                for _ in range(2):
                    time.sleep(0.035)
                    count = ask(p, "c")[0]
                    assert count == 2, (k, count)
                    total += count
            assert total == 100 and ask(p, "c") == [0]
            print(json.dumps(dict(control_thread_reclaimed=total)), flush=True)

        r = f.measure("sanitized", 2.4, {1: [101, 102]}, swaps)
        clean(r, 48000, 256)
        for worker in list(f.groups):
            f.close(worker)


if __name__ == "__main__":
    run()
