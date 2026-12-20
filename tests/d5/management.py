"""No signal source or route. Test grant, idle supervision and explicit recovery."""

from live import Live, ExitStack, worker, out
import os, signal, time, subprocess as sp


def check(stack):
    f = Live(stack, 256, True)

    def verify(s):
        w = worker(s, f.id)
        assert w["binding"] and w["render_permitted"] and not w["safety_mute"]
        assert (
            not w["links"] and w["native"]["samples"] == 0 and not w["applied_sequence"]
        )
        return w

    old = verify(f.status)
    print("idle prepared", old["generation"], old["native"]["received"])
    f.edit("rack-stop", f.id)
    f.wait(lambda s: worker(s, f.id)["state"] == "stopped")
    assert not os.path.exists("/proc/" + str(old["pid"]))
    for fault in [signal.SIGKILL, signal.SIGSTOP, None]:
        f.edit("rack-restart", f.id)
        w = verify(f.wait(lambda s: worker(s, f.id).get("native")))
        assert w["generation"] > old["generation"] and w["pid"] != old["pid"]
        old = w
        if not fault:
            break
        t = time.monotonic()
        os.kill(w["pid"], fault)
        s = f.wait(lambda s: worker(s, f.id)["state"] == "quarantined")
        duration = time.monotonic() - t
        assert duration <= 2 and not os.path.exists("/proc/" + str(w["pid"]))
        w = worker(s, f.id)
        assert w["restart_required"] and not w["render_permitted"]
        print("quarantined", fault, round(duration * 1000, 1), "ms", w["fault"])
    f.stop()
    args = [*f.base, "serve-studio", str(f.server.pid), "--edit"]
    grant = f.env.pop("SHOAL_D5_PRIVATE")
    r = sp.run(
        args,
        env=dict(f.env, SHOAL_D5_PRIVATE=grant + "0"),
        timeout=3,
        capture_output=True,
    )
    assert r.returncode and b"requires the exact disposable" in (r.stderr + r.stdout), r
    print("wrong grant refused")
    f.p = f.start(*args)
    s = f.wait(lambda s: not s["studio"]["scanning"], timeout=20)
    assert not s.get("private_diagnostic")
    f.edit("activate", allow=(2,))
    assert not worker(f.wait(), f.id)["render_permitted"]
    print("restart without grant refused audio")
    f.stop()


if __name__ == "__main__":
    with ExitStack() as stack:
        check(stack)
