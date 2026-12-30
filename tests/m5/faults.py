"""No playback. Exercise both the disposable state owner and rack owner."""

from mixed import Fixture, it, launch, bundle, uri, ExitStack
from catalogue import descriptor
from pathlib import Path
import subprocess as sp, os, json, shutil, time, uuid, signal, select


def check(stack):
    f = Fixture(stack)
    f.env["SHOAL_PLUGIN_CONFIG_HOME"] = str(f.root / "profile")
    folder = f.root / "lv2"
    folder.mkdir()
    f.env["LV2_PATH"] = str(folder)
    test = folder / "test.lv2"
    test.mkdir()
    meta = Path("tests/m5/probe.ttl").read_text()
    (test / "manifest.ttl").write_text(meta)
    sp.run(
        ["cc", "-fPIC", "-shared", "tests/m5/probe.c", "-o", test / "plugin.so"],
        check=True,
    )
    duplicate = shutil.copytree(test, folder / "duplicate.lv2")
    for name, text in [
        (
            "feature",
            meta.replace("http://lv2plug.in/ns/ext/urid#map", "urn:studio:unsupported"),
        ),
        ("malformed", "?"),
        ("escape", meta.replace("<plugin.so>", "<../plugin.so>")),
        ("remote", meta.replace("<plugin.so>", "<https://invalid.example/remote>")),
    ]:
        other = shutil.copytree(test, folder / (name + ".lv2"))
        (other / "manifest.ttl").write_text(text)
    if not Path("/usr/lib/lv2/ZamComp.lv2").is_dir():
        shutil.copytree(it.OUT / "usr/lib/lv2/ZamComp.lv2", folder / "ZamComp.lv2")
    doc = json.loads(f.session.read_text())
    doc.update(schema=4, chains=[])
    f.session.write_text(json.dumps(doc))

    def edit(kind, allow=(0,), expect=None, **args):
        result = f.edit(
            "rack-plugin", json.dumps({kind: args}), allow=allow, expect=expect
        )
        print(kind, result["message"][:75])
        return result

    def scan():
        edit("scan", folder=None, retry=False)
        return f.wait(lambda v: not v["studio"]["scanning"])["studio"]

    st = launch(f)["studio"]
    f.audit()
    diag = st["catalog"]["diagnostics"]
    print(diag)
    for word in (
        "unsupported",
        "malformed.lv2",
        "escape.lv2",
        "remote.lv2",
        "Ambiguous LV2 ID · urn:studio:test",
    ):
        assert any(word in msg for msg in diag)
    a, b = [d["plan"] for d in doc["racks"][:2]]

    def item(plan, label):
        d = descriptor(f, label)
        lane = [plan["inputs"][0]["port"]["id"]]
        controls = {
            pin["key"]: port["default"]
            for pin, port in zip(d["lv2"]["pins"], d["ports"])
            if port["input"] and pin["kind"] not in ("sequence", "audio")
        }
        return dict(
            id=str(uuid.uuid4()),
            plugin=d,
            controls=controls,
            inputs=lane + ([None] if "Zam" in label else []),
            outputs=lane,
        )

    i = item(a, "urn:studio:test")
    z = item(b, "urn:zamaudio:ZamComp")
    a, b = a["id"], b["id"]
    edit("insert", (2,), rack=a, instance=i, unity=False)
    shutil.rmtree(duplicate)
    st = scan()
    edit("insert", rack=a, instance=i, unity=False)
    edit("insert", rack=b, instance=z, unity=False)
    edit("apply_preset", rack=b, id=z["id"], factory=True, name="VocalLeveller")

    def disk():
        return json.loads(f.session.read_text())

    def snapshot():
        p = f.start(*f.base, "studio-watch", "--json")
        try:
            for _ in range(20):
                assert select.select([p.stdout], [], [], 2)[0]
                r = json.loads(p.stdout.readline())["racks"]
                if b in r:
                    return r
        finally:
            p.terminate()
            p.wait(3)

    def setx(value, allow=(0,), expect=None):
        return edit(
            "set",
            allow,
            expect,
            rack=a,
            id=i["id"],
            key="urn:studio:gain",
            value=value,
            temporary=False,
        )

    stale = f.call("rack-preview")["expect"]
    setx(2)
    setx(3, (3,), stale)
    s = f.wait(lambda s: len(s["studio"]["runners"]) == 2)["studio"]["runners"]
    saved = disk()
    assert (
        saved["chains"][1]["processors"][0]["controls"]
        == z["plugin"]["lv2"]["factory"]["VocalLeveller"]["controls"]
    )
    for val in (5, 6, 7, 8):
        prev = snapshot()[b]["report"]["frames"]
        t = time.monotonic()
        setx(val, (2,))
        r = snapshot()
        print("failure s", val, round(time.monotonic() - t, 3))
        assert (
            r[b]["report"]["frames"] > prev
            and f.wait()["studio"]["runners"] == s
            and saved == disk()
        )
    for sig in [signal.SIGSTOP, signal.SIGKILL, None]:
        pid = f.wait(lambda v: a in v["studio"]["runners"])["studio"]["runners"][a][
            "pid"
        ]
        path = test / "manifest.ttl"
        if sig:
            os.kill(pid, sig)
        else:
            path.write_text(meta + "\n# changed\n")
        v = f.wait(lambda v: a in v["studio"]["faults"], timeout=4)
        print(v["studio"]["faults"][a])
        assert (
            a not in snapshot()
            and disk() == saved
            and v["studio"]["runners"][b] == s[b]
        )
        if not sig:
            scan()
            edit("recover", (2,), rack=a)
            path.write_text(meta)
            scan()
        edit("recover", rack=a)
    assert not f.audit()
    f.stop()
    print("PASS LV2 preparation, containment and explicit recovery")


if __name__ == "__main__":
    with ExitStack() as stack:
        check(stack)
