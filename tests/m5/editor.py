"""Probe X11 parent capability on a fresh headless XWayland only."""

from mixed import bundle, qa, ExitStack, it
import subprocess as sp

ttl = (bundle / "ui.ttl").read_text().split("lv2:requiredFeature")[1].split(";")[0]
assert all(
    s in ttl for s in ("ui:parent", "ui:idleInterface", "urid:map", "/instance-access")
)
assert "X11UI" in (bundle / "manifest.ttl").read_text()
with ExitStack() as stack:
    env = qa.display(stack)
    sp.run(["cc", "tests/m5/parent.c", "-o", it.OUT / "parent", "-lX11"], check=True)
    # Keep XWayland and its client together, away from desktop sockets and locks.
    runtime = env["XDG_RUNTIME_DIR"]
    sp.run(
        [
            "bwrap", "--die-with-parent", "--unshare-pid", "--unshare-net",
            "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc",
            "--tmpfs", "/tmp", "--bind", runtime, runtime,
            "sh", "-ec",
            """
            mkdir /tmp/.X11-unix
            export __EGL_VENDOR_LIBRARY_FILENAMES=/dev/null
            mkfifo /tmp/ready
            Xwayland :99 -glamor off -extension GLX -displayfd 3 -nolisten tcp -noreset 3>/tmp/ready &
            server=$!
            trap 'kill "$server" 2>/dev/null || true' EXIT
            read -r screen </tmp/ready
            test "$screen" = 99
            DISPLAY=:99 "$1"
            """,
            "editor-test", it.OUT / "parent",
        ],
        env=env, check=True, timeout=10,
    )
    print("RNNoise UI declined before instantiation. Requires", ttl.strip())
