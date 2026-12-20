"""Probe X11 parent capability on a fresh headless XWayland only."""

from mixed import bundle, qa, ExitStack, it
import os, subprocess as sp, select

ttl = (bundle / "ui.ttl").read_text().split("lv2:requiredFeature")[1].split(";")[0]
assert all(
    s in ttl for s in ("ui:parent", "ui:idleInterface", "urid:map", "/instance-access")
)
assert "X11UI" in (bundle / "manifest.ttl").read_text()
with ExitStack() as stack:
    env = qa.display(stack)
    r, w = os.pipe()
    stack.callback(os.close, r)
    child = stack.enter_context(
        sp.Popen(
            ["Xwayland", "-displayfd", str(w), "-nolisten", "tcp", "-noreset"],
            env=env,
            pass_fds=(w,),
        )
    )
    os.close(w)
    stack.callback(child.terminate)
    assert select.select([r], [], [], 6)[0]
    screen = os.read(r, 64).strip()
    assert screen.isdigit() and child.poll() is None
    env["DISPLAY"] = ":" + screen.decode()
    sp.run(["cc", "tests/m5/parent.c", "-o", it.OUT / "parent", "-lX11"], check=True)
    sp.run([it.OUT / "parent"], env=env, check=True, timeout=4)
    print("RNNoise UI declined before instantiation. Requires", ttl.strip())
