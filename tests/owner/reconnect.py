"""Observe a rendered frame in the running private qualification, then SIGKILL."""

from contextlib import ExitStack
import json, os, runpy, signal, subprocess as sp, sys, time
from pathlib import Path
from studio import out

pid = int(sys.argv[1])
proc = Path("/proc") / str(pid)
assert (proc / "exe").resolve() == out / "release" / "shoal"
env = dict(
    x.split("=", 1) for x in (proc / "environ").read_text().split("\0") if "=" in x
)
root = Path(env["XDG_RUNTIME_DIR"])
assert (
    root.parent == Path("/tmp")
    and root.name.startswith("shoal-")
    and env.pop("SHOAL_D5_PRIVATE").startswith(str(root / "shoal-m0") + ":")
)


def status():
    data = json.loads(
        sp.check_output(
            [
                out / "release" / "shoal",
                "--remote",
                root / "shoal-m0",
                "--session",
                "studio",
                "status",
                "--json",
            ],
            env=env,
        )
    )
    assert data["owner_preview"]["armed"] and all(
        w["render_permitted"] for w in data["muted_workers"]
    )
    return (
        [w["pid"] for w in data["muted_workers"]],
        [w["native"]["samples"] for w in data["muted_workers"]],
        sorted(e["serial"] for e in data["links"]),
    )


before = status()
with ExitStack() as stack:
    screen = runpy.run_path("tests/m1/check.py")["display"](stack)
    env.update(WAYLAND_DISPLAY=screen["WAYLAND_DISPLAY"], LIBGL_ALWAYS_SOFTWARE="1")
    for i in range(2):
        gui = stack.enter_context(
            sp.Popen(
                [
                    out / "release" / "shoal",
                    "--remote",
                    root / "shoal-m0",
                    "--gui",
                    "--session",
                    "studio",
                    "--attach",
                ],
                env=env,
            )
        )
        stack.callback(gui.kill)
        end = time.monotonic() + 7
        img = out / "soak" / f"rendered-{i}.png"
        while True:
            assert gui.poll() is None and time.monotonic() < end
            sp.run(["grim", img], env=screen, check=True)
            if img.stat().st_size > 100000:
                break
            time.sleep(0.05)
        print(gui.pid, img.stat().st_size)
        gui.kill()
        assert gui.wait(2) == -signal.SIGKILL
        after = status()
        assert (
            before[0] == after[0]
            and before[2] == after[2]
            and all(x < y for x, y in zip(before[1], after[1]))
        )
        print(after[:2], len(after[2]))
        before = after
