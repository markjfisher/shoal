"""Installed commands against the private fixture, never the desktop."""

import os, sys, json, subprocess as sp, time, contextlib, copy, uuid
from pathlib import Path

assert __debug__ and os.environ["SHOAL_INSTALLED_TEST"]
sys.path.insert(0, "tests/owner")
from check import Preview

cli = Path(sys.argv[1]).absolute()


def exercise(f, case):
    f.env.update(SHOAL_D5_PRIVATE=f"{f.socket}:{f.server.pid}")
    f.base[0] = cli.resolve().with_name("shoal-engine")
    cfg = f.root / "shoal/config.toml"
    f.env["LV2_PATH"] = Path.home() / "audio/plugins/lv2"
    cfg.write_text('[session]\ndefault="studio.json"\n')

    def run(*args, ok=True):
        p = sp.run(
            [cli, *args],
            env=f.env,
            cwd=f.root,
            timeout=65,
            capture_output=True,
            text=True,
        )
        if (p.returncode == 0) != ok:
            print((f.root / "shoal/logs/service.log").read_text()[-800:])
            raise AssertionError((args, p.returncode, p.stdout[:500], p.stderr))
        return p.stdout

    def status():
        return json.loads(run("status", "--json"))

    def cleanup():
        if status()["service"] != "stopped":
            run("emergency-stop")

    def recovery(selective):
        def snapshot():
            return [
                (p.read_bytes(), p.stat().st_mtime_ns) if p.exists() else None
                for p in (f.session, f.session.with_suffix(".previous.json"))
            ]

        marker = f.session.with_suffix(".running")
        if selective:
            # On disk state when an explicit edit has yet to be confirmed.
            f.doc["routes"][1][
                "paused"
            ] = "Interrupted operation · review before resume"
            f.session.write_text(json.dumps(f.doc))
        before = snapshot()
        run("start")
        if not selective:
            run("emergency-stop")
            assert marker.read_text() == f.doc["uuid"]
            marker.write_text("different")
            run("start", ok=False)
            assert marker.read_text() == "different"
            marker.write_text(f.doc["uuid"])
            run("start")
            s = status()
            assert len(f.links()) == 41 and all(
                w["render_permitted"] for w in s["muted_workers"]
            )
            assert snapshot() == before
            print(
                "PASS automatic interrupted start, unchanged session and previous save"
            )
            run("stop")
            assert f.links() == f.original
            return
        s = status()
        _, line, master = s["muted_workers"][:3]
        key = f.doc["routes"][0]["key"]
        f.edit("pause", key)
        f.edit("rack-stop", line["id"], "--release")
        f.wait(lambda t: not t["muted_workers"][1]["pid"] and not t["pending"])
        os.kill(master["pid"], 9)
        f.wait(lambda t: t["muted_workers"][2]["fault"] and not t["pending"])
        paused = snapshot()
        run("emergency-stop")
        run("start")
        s = status()
        assert [w["restart_required"] for w in s["muted_workers"]] == [
            False,
            True,
            True,
            False,
            False,
        ]
        assert [i for i, r in enumerate(s["routes"]) if r["state"] == "paused"] == [
            0,
            1,
        ]
        assert snapshot() == paused
        for w in (line, master):
            f.edit("rack-restart", w["id"])
            f.wait(
                lambda t: not t["pending"]
                and all(x["state"] != "starting" for x in t["muted_workers"])
            )
        f.edit("resume", key)
        f.wait(lambda t: len(t["links"]) == 40 and not t["pending"])
        f.edit("resume", f.doc["routes"][1]["key"])
        f.wait(lambda t: len(t["links"]) == 41 and not t["pending"])
        run("emergency-stop")
        run("start")
        assert all(w["render_permitted"] for w in status()["muted_workers"])
        run("stop")
        assert not marker.exists() and f.links() == f.original
        print(
            "PASS selective pause, stop, worker fault, explicit release and external ownership"
        )

    stack.callback(cleanup)
    if case != "lifecycle":
        return recovery(case == "selective")
    a, b = [
        sp.Popen(
            [cli, "start"], env=f.env, cwd=f.root, stdout=sp.PIPE, stderr=sp.STDOUT
        )
        for _ in range(2)
    ]
    for c in (a, b):
        print(c.communicate(timeout=65)[0].decode()[:512])
        assert c.returncode == 0, (f.root / "shoal/logs/service.log").read_text()[-500:]
    s = status()
    assert len(s["links"]) == 41 and all(
        w["render_permitted"] for w in s["muted_workers"]
    )
    print("PASS raced starts")
    orig = {w["name"]: w["pid"] for w in s["muted_workers"]}
    plan = f.doc["racks"][0]["plan"]
    rack = plan["id"]

    def settled(s):
        return all(
            w["render_permitted"]
            and w["applied_sequence"] == w["requested_sequence"]
            and w["applied_sequence"]
            for w in s["muted_workers"][:5]
        )

    def change(op, **kwargs):
        before = f.wait(settled)["muted_workers"][0]["applied_sequence"]
        f.edit("rack-plugin", json.dumps({op: dict(rack=rack, **kwargs)}))
        state = f.wait(
            lambda v: settled(v) and v["muted_workers"][0]["applied_sequence"] > before
        )
        assert orig == {w["name"]: w["pid"] for w in state["muted_workers"]}
        print("PASS live", op)

    gain = copy.deepcopy(f.doc["chains"][0]["processors"][0])
    gain.update(id=str(uuid.uuid4()), controls={"p0": 0.6})
    change("insert", instance=gain, unity=False)
    change("move", id=gain["id"], to=0)
    change("set", id=gain["id"], key="p0", value=0.75, temporary=False)
    change("remove", id=gain["id"])
    f.edit(
        "rack-plugin",
        json.dumps({"remove": dict(rack=rack, id=gain["id"])}),
        allow=(3,),
        expect=s["expect"],
    )
    print("PASS stale refused")
    live = f.links()
    current = json.loads(f.session.read_bytes())
    f.edit(
        "rack-plugin",
        json.dumps(
            {"upgrade": dict(uuid=current["uuid"], revision=current["revision"])}
        ),
    )
    lv = next(
        p
        for p in json.loads(Path("target/m5/mixed.json").read_bytes())["chains"][0][
            "processors"
        ]
        if p["plugin"]["format"] == "LV2"
    )
    lv.update(id=str(uuid.uuid4()), inputs=gain["inputs"], outputs=gain["outputs"])
    change("insert", instance=lv, unity=False)
    change(
        "set",
        id=lv["id"],
        key=next(k for k in lv["controls"] if k.endswith(":vad_threshold")),
        value=0.75,
        temporary=False,
    )
    assert f.links() == live
    print("PASS mixed LV2/LADSPA")
    master = f.doc["racks"][2]["plan"]
    reader = sp.Popen([*f.base, "watch", "--json"], env=f.env, stdout=sp.PIPE)
    try:
        for i in range(100):

            def seq(t):
                return t["muted_workers"][2]["applied_sequence"]

            before = seq(f.wait(settled))
            f.edit(
                "rack-commit",
                json.dumps(
                    dict(
                        address=dict(
                            rack=master["id"],
                            processor=master["outputs"][0]["port"]["id"],
                            key="trim",
                        ),
                        values=[-12.0 if i % 2 == 0 else -11.0],
                    )
                ),
            )
            s = f.wait(lambda v: settled(v) and seq(v) > before)
            assert not any(w["native"]["late"] for w in s["muted_workers"])
    finally:
        reader.kill()
        reader.wait()
    assert f.links() == live
    print("PASS 100 commits with applied feedback and unread watch client")
    line = copy.deepcopy(f.doc["racks"][1])
    old = line["plan"]["inputs"][0]
    new = copy.deepcopy(old)
    new["port"].update(id=str(uuid.uuid4()), label="Spare", channel=None)
    line["plan"]["inputs"].append(new)
    f.edit("rack-edit", json.dumps(line), "--release")
    s = f.wait(
        lambda v: len(v["links"]) == 41
        and v["muted_workers"][1]["pid"] != orig["Line"]
        and settled(v),
        timeout=8,
    )
    assert all(
        orig[w["name"]] == w["pid"] for w in s["muted_workers"] if w["name"] != "Line"
    )
    assert len(live.items() - f.links().items()) == 4
    print("PASS port replacement, one PID and four related links changed")
    run("restart")
    assert status()["instance"] != s["instance"]
    run("stop")
    assert f.links() == f.original
    conf = f.root / "alt.toml"
    conf.write_text(
        '[session]\ndefault="data/shoal/sessions/studio.json"\n[service]\nrestore_routes=false\n'
    )
    run("start", "--config", conf)
    assert status()["service"] == "inactive"
    run("stop")
    run("new", "other")
    run("start", "--session", "other")
    assert status()["session"] == "other"
    run("stop")
    print("PASS config and session overrides")
    fg = sp.Popen([cli, "foreground", "--session", "other"], env=f.env, cwd=f.root)
    try:
        end = time.monotonic() + 10
        while status()["service"] == "stopped":
            assert time.monotonic() < end and fg.poll() is None
        run("foreground", "--session", "other", ok=False)
        fg.terminate()
        assert fg.wait(8) == 0 and status()["service"] == "stopped"
    finally:
        if fg.poll() is None:
            fg.kill()
    print("PASS foreground exclusion and SIGTERM")


cases = ["automatic", "selective"]
if "--recovery" not in sys.argv:
    cases.insert(0, "lifecycle")
# The private driver audit tracks at most 128 links per server lifetime.
for case in cases:
    with contextlib.ExitStack() as stack:
        exercise(Preview(stack), case)
