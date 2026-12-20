"""Malformed and stale graph changes, private failure containment."""

from studio import Fixture, launch, it, bundle, ExitStack
import signal, os, time, json, copy, subprocess as sp


def check(stack):
    f = Fixture(stack)
    f.env["SHOAL_PLUGIN_CONFIG_HOME"] = str(f.root / "profile")
    f.env["LV2_PATH"] = str(bundle.parent)
    f.session.unlink()
    path = it.OUT / "Voice.json"
    original = json.loads(path.read_bytes())
    for kind in ["version", "cycle", "outside", "recursive", "position", "too many"]:
        bad = copy.deepcopy(original)
        g = bad["chains"][0]["network"]
        b = g["nodes"][2]["kind"]["rack"]
        if kind == "version":
            bad["schema"] = 4
        if kind == "outside":
            b["cables"][0]["from"][0] = g["id"]
        if kind == "recursive":
            b["nodes"][0]["id"] = b["id"]
        if kind == "cycle":
            b["cables"][1]["from"] = [b["nodes"][0]["id"], 0]
            b["cables"][1]["weight"] = 0
        if kind == "position":
            g["positions"] = {g["nodes"][0]["id"]: [0, 1e9]}
        if kind == "too many":
            b["cables"] *= 205
        tmp = f.root / "bad.json"
        tmp.write_text(json.dumps(bad))
        v = sp.run(
            [f.base[0], "--import", tmp, "studio"], env=f.env, capture_output=True
        )
        assert v.returncode and not f.session.exists(), kind
        print(kind, v.stderr[:90])
    f.run(f.base[0], "--import", path, "studio")

    def disk():
        return json.loads(f.session.read_text())

    launch(f)
    runners = lambda: f.wait(lambda s: len(s["studio"]["runners"]) == 2)["studio"][
        "runners"
    ]
    a, b = [c["rack"] for c in disk()["chains"]]
    before = runners()
    f.audit()

    def edit(c, code=0, expect=None):
        result = f.edit(
            "rack-plugin",
            json.dumps({"modular": dict(chain=c, unity=False)}),
            allow=(code,),
            expect=expect,
        )
        print(result["message"][:95])

    c = disk()["chains"][0]
    token = f.wait()["expect"]
    c["network"]["nodes"][-1]["name"] = "Copied"
    edit(c)
    edit(c, 3, token)
    saved = disk()
    c["network"]["cables"][0]["from"][1] = 99
    edit(c, 2)
    assert saved == disk() and runners() == before
    for sig in [signal.SIGKILL, signal.SIGSTOP]:
        live = runners()
        assert live[b] == before[b]
        pid = live[a]["pid"]
        assert os.readlink(f"/proc/{pid}/exe").endswith("/shoal-ladspa")
        t = time.monotonic()
        os.kill(pid, sig)
        s = f.wait(lambda v: a in v["studio"]["faults"], timeout=4)
        print(sig, s["studio"]["faults"][a], time.monotonic() - t)
        assert s["studio"]["runners"] == {b: before[b]} and saved == disk()
        f.edit("rack-plugin", json.dumps({"recover": {"rack": a}}))
        assert runners()[a]["generation"] > live[a]["generation"]
    prev = f.session.with_suffix(".previous.json")
    prev.unlink()
    prev.mkdir()
    c = disk()["chains"][0]
    c["network"]["nodes"][-1]["name"] = "Refuse"
    edit(c, 4)
    assert saved == disk() and f.wait()["fault"] and not f.audit()
    print("PASS graph checks, inactive private service, saved document intact")


if __name__ == "__main__":
    with ExitStack() as stack:
        check(stack)
