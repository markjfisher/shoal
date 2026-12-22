"""Private native F32 output, including direct downstream sample verification."""

import os, signal, struct, sys, time
from pathlib import Path

assert __debug__ and os.environ["SHOAL_INSTALLED_TEST"]
sys.path.insert(0, "tests/owner")
from faults import setup, Preview, ExitStack, counter, start


def check(f, kind):
    setup(f, kind)
    f.launch()
    f.stage()
    src = start(f, "source", 3, True, 512)
    f.env["SHOAL_D5_IDENTITY"] = "receiver"
    start(f, "receiver", 1, False, 512)
    f.link("app0:monitor_FL", "receiver:lane-0")
    f.link("source:lane-1", "capture:input_AUX1")
    old = f.wait(
        lambda s: all(
            w["render_permitted"] and not w["ramp"] for w in s["muted_workers"]
        )
    )
    pid = old["muted_workers"][0]["pid"]
    os.kill(src.pid, signal.SIGUSR2)
    source = f.root / "source"
    receiver = f.root / "receiver"
    until = time.monotonic() + 4
    while True:
        with source.open("rb") as fh:
            fh.seek(-4, 2)
            first = struct.unpack("I", fh.read(4))[0]
        if first and counter(source)[0] > first + 60:
            break
        assert time.monotonic() < until
        time.sleep(0.01)
    s = f.wait()
    w, peer = s["muted_workers"]
    assert peer["pid"] == old["muted_workers"][1]["pid"] and peer["render_permitted"]
    blocks, failed, *_ = counter(receiver)
    pcm = memoryview(receiver.read_bytes())[32 : 32 + blocks * 4096].cast("f")
    if kind == 4:
        assert w["pid"] == pid and w["render_permitted"], w["fault"]
        assert not failed
        lane = w["native"]["meters"]["outputs"][0]
        assert lane["over_range"] and lane["hold"] == 1.25 and lane["peak"] < 1, lane
        start_index = next(i for i, x in enumerate(pcm) if abs(x) > 1)
        assert list(pcm[start_index : start_index + 16384]) == [-1.25, 1.25] * 8192
        assert sum(abs(x) > 1 for x in pcm) == 16384
        assert any(0 < abs(x) < 1 for x in pcm[start_index + 16384 :])
        print(
            "PASS ±1.25 exact for 16,384 samples, overload held, normal output resumed"
        )
    else:
        assert w["state"] == "quarantined" and "power overflow" in w["fault"], w
        assert all(abs(x) < 1 for x in pcm)
        print("PASS extreme output contained before publication, peer retained")
    f.link("-d", "app0:monitor_FL", "receiver:lane-0")
    f.link("-d", "source:lane-1", "capture:input_AUX1")
    f.shutdown()


for injection in (4, 5):
    with ExitStack() as stack:
        check(Preview(stack, Path("target/d5/edges/build").resolve()), injection)
