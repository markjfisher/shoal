"""Private M0 graph, real plugin processes, zero playback."""

import json, os, signal, shutil, time, uuid, subprocess as sp, select
from contextlib import ExitStack
from workflow import Fixture, RN, launch
from catalogue import descriptor
from signal_check import amp, zam


def check(stack):
    f = Fixture(stack)
    folder = f.root / "effects"
    folder.mkdir()
    f.env["LADSPA_PATH"] = str(folder)
    for name, mode in [("crash", "SIGKILL"), ("stall", "SIGSTOP")]:
        sp.run(
            [
                "cc",
                "-shared",
                "-fPIC",
                "-DFAULT=" + mode,
                "tests/m4/fault.c",
                "-o",
                folder / (name + ".so"),
            ],
            check=True,
        )
    (folder / "bad.so").write_text("Not a library")
    copy = folder / "duplicate.so"
    shutil.copyfile(amp, copy)
    plugin = folder / "voice.so"
    shutil.copyfile(RN, plugin)
    # Distinguish this fixture from a byte-identical system installation.
    (folder / "zam.so").write_bytes(zam.read_bytes() + b"private fixture")
    original = f.session.read_bytes()
    command = f.run(f.base[0], "--preview-studio", "studio").splitlines()[-1].split()
    assert f.session.read_bytes() == original
    f.run(f.base[0], *command)
    assert f.session.with_suffix(".previous.json").read_bytes() == original

    def disk():
        return json.loads(f.session.read_bytes())

    assert disk() == dict(json.loads(original), schema=3, revision=1, chains=[])

    def edit(kind, allow=(0,), expect=None, **args):
        return f.edit(
            "rack-plugin", json.dumps({kind: args}), allow=allow, expect=expect
        )

    def scan(retry=False):
        start = time.monotonic()
        edit("scan", folder=None, retry=retry)
        s = f.wait(lambda v: not v["studio"]["scanning"], timeout=10)
        print("retry" if retry else "rescan", round(time.monotonic() - start, 3))
        return s["studio"]

    t = time.monotonic()
    s = launch(f)
    print("first scan", time.monotonic() - t, s["studio"]["catalog"]["diagnostics"])
    st = s["studio"]
    for word in ["crash.so", "bad.so", "stall.so", "timeout", "Shared ID"]:
        assert any(word in line for line in st["catalog"]["diagnostics"])
    f.edit("activate", allow=(2,))
    f.audit()
    mono, stereo, mix = [x["plan"] for x in disk()["racks"]]
    a, b = mono["id"], stereo["id"]

    def insert(plan, label, controls, allow=(0,)):
        d = descriptor(f, label)
        ids = [i["port"]["id"] for i in plan["inputs"]]
        if label == "ZamComp":
            ids = ids[:1]
        item = dict(
            id=str(uuid.uuid4()),
            plugin=d,
            inputs=ids + ([None] if label == "ZamComp" else []),
            outputs=ids,
            controls=controls,
        )
        edit("insert", rack=plan["id"], instance=item, unity=False, allow=allow)
        return item["id"]

    insert(stereo, "amp_stereo", {"p0": 1.5}, (2,))
    copy.unlink()
    t = time.monotonic()
    st = scan()
    assert time.monotonic() - t < 4
    st = scan(True)
    assert any("timeout" in line for line in st["catalog"]["diagnostics"])
    insert(stereo, "amp_stereo", {"p0": 1.5})
    v = insert(mono, "noise_suppressor_mono", {"p2": 70, "p3": 500, "p4": 0})
    z = insert(
        mix,
        "ZamComp",
        dict(zip(["p" + str(i) for i in range(3, 11)], [5, 100, 1, 4, -18, 0, 1, 0])),
    )

    def running():
        s = f.wait(lambda s: len(s["studio"]["runners"]) == 3)
        f.check(s)
        return s["studio"]["runners"]

    def watch():
        p = f.start(*f.base, "studio-watch", "--json")
        try:
            for _ in range(12):
                assert select.select([p.stdout], [], [], 2)[0]
                r = json.loads(p.stdout.readline())["racks"]
                if b in r and mix["id"] in r:
                    assert r[mix["id"]]["report"]["readings"][z]["p11"] >= 0
                    return r
        finally:
            p.terminate()
            p.wait(3)
        raise AssertionError("No current feedback")

    initial = running()
    prior = watch()
    stale = f.call("rack-preview")["expect"]

    def set_control(key, x, allow=(0,), expect=None):
        edit(
            "set",
            rack=a,
            id=v,
            key=key,
            value=x,
            temporary=False,
            allow=allow,
            expect=expect,
        )

    set_control("p2", 65)
    set_control("p2", 60, (3,), stale)
    for k, x in [("p5", 1), ("p2", 100), ("p2", 1.5)]:
        set_control(k, x, (2,))
    assert (
        running() == initial
        and watch()[a]["report"]["frames"] > prior[a]["report"]["frames"]
    )
    saved = disk()

    def failed():
        s = f.wait(lambda s: a in s["studio"]["faults"], timeout=4)
        state = s["studio"]
        assert a not in state["runners"]
        assert state["runners"][b] == initial[b]
        r = watch()
        assert a not in r and r[b]["report"]["frames"] > prior[b]["report"]["frames"]
        assert saved == disk()
        print("latched", state["faults"][a], "unrelated", r[b]["report"]["frames"])

    for sig in [signal.SIGKILL, signal.SIGSTOP]:
        r = running()
        t = time.monotonic()
        os.kill(r[a]["pid"], sig)
        if sig == signal.SIGSTOP:
            time.sleep(0.6)
            assert a not in watch()
        failed()
        print("fault to verified isolation s", time.monotonic() - t)
        edit("recover", rack=a)
        assert running()[a]["generation"] > r[a]["generation"]
    for change in ["missing", "changed"]:
        running()
        if change == "missing":
            plugin.unlink()
        else:
            os.replace(shutil.copyfile(amp, folder / "new"), plugin)
        failed()
        scan()
        edit("recover", rack=a, allow=(2,))
        shutil.copyfile(RN, plugin)
        scan()
        failed()
        edit("recover", rack=a)
    running()
    assert not f.audit()
    os.kill(running()[a]["pid"], signal.SIGKILL)
    failed()
    f.stop()
    s = launch(f)
    assert a in s["studio"]["faults"] and saved == disk()
    edit("recover", rack=a)
    running()
    watch()
    f.stop()
    print(
        "PASS migration, collision, quarantine, hang, crash, missing, changed, explicit recovery, no native links"
    )


if __name__ == "__main__":
    with ExitStack() as stack:
        check(stack)
