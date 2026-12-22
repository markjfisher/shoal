"""Two installed clients in a headless private compositor with isolated XDG."""

import sys, os, time, runpy, subprocess as sp, json, signal
from pathlib import Path

assert __debug__ and os.environ["SHOAL_INSTALLED_TEST"]
sys.path.insert(0, "tests/owner")
from check import Preview, ExitStack, out

cli = Path(sys.argv[1]).resolve()
with ExitStack() as stack:
    f = Preview(stack)
    screen = runpy.run_path("tests/m1/check.py")["display"](stack)
    f.env.update(
        WAYLAND_DISPLAY=screen["WAYLAND_DISPLAY"],
        LIBGL_ALWAYS_SOFTWARE="1",
        SHOAL_D5_PRIVATE=f"{f.socket}:{f.server.pid}",
    )

    def run(*args, ok=True):
        p = sp.run(
            [cli, *args],
            env=f.env,
            cwd=f.root,
            capture_output=True,
            text=True,
            timeout=40,
        )
        assert (p.returncode == 0) == ok, (p.returncode, p.stderr)
        return p.stdout

    run("start", ok=False)
    cfg = f.root / "shoal/config.toml"
    cfg.write_text('[session]\ndefault="studio.json"\n')
    info = f.root / "shoal/studio.json"
    info.write_text(json.dumps(dict(pid=f.server.pid, identity=["old", "0"])))
    f.env["SHOAL_D5_PRIVATE"] = f"{f.socket}:1"
    run("start", ok=False)
    assert f.links() == f.original
    f.env["SHOAL_D5_PRIVATE"] = f"{f.socket}:{f.server.pid}"
    print("PASS missing config and wrong fixture grant refused")
    run("start")
    stack.callback(lambda: run("emergency-stop", ok=True) if info.exists() else None)

    def snapshot():
        s = json.loads(run("status", "--json"))
        return (
            s["instance"],
            [w["pid"] for w in s["muted_workers"]],
            f.links(),
            [w["callbacks"] for w in s["muted_workers"]],
        )

    before = snapshot()
    windows = [f.start(cli, "gui", cwd=f.root) for _ in range(2)]
    end = time.monotonic() + 10
    img = out / "attached.png"
    while True:
        assert time.monotonic() < end and all(p.poll() is None for p in windows)
        tree = sp.check_output(["swaymsg", "-t", "get_tree", "-r"], env=screen).replace(
            b" ", b""
        )
        if all(f'"pid":{p.pid}'.encode() in tree for p in windows):
            sp.run(["grim", img], env=screen, check=True)
            if img.stat().st_size > 100000:
                break
        time.sleep(0.05)
    windows[0].send_signal(signal.SIGINT)
    windows[0].wait(3)
    assert windows[1].poll() is None
    windows[1].kill()
    windows[1].wait(3)
    after = snapshot()
    assert before[:3] == after[:3] and all(a < b for a, b in zip(before[-1], after[-1]))
    cfg.write_text("corrupt")
    run("stop")
    assert f.links() == f.original
    print(
        "PASS stale metadata, two clients, advancing clocks, PID/serial retention, stopped despite edited config"
    )
