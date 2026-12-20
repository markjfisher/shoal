"""Imported documents grant no authority. Check failed publication and recalls."""

from mixed import Fixture, it, launch, bundle, ExitStack, uri
import subprocess as sp, json, os, copy


def run(stack):
    f = Fixture(stack)
    f.env["SHOAL_PLUGIN_CONFIG_HOME"] = str(f.root / "profile")
    f.env["LV2_PATH"] = ""
    f.env["HOME"] = str(f.root)
    f.session.unlink()
    path = it.OUT / "mixed.json"
    doc = json.loads(path.read_text())
    for kind in ["path", "length", "type", "schema", "preset"]:
        broken = copy.deepcopy(doc)
        t = broken["chains"][0]["processors"][1]
        p = next(iter(t["state"].values()))
        if kind == "path":
            p["kind"] = "http://lv2plug.in/ns/ext/atom#Path"
        if kind == "length":
            p["value"] = "a" * 16385
        if kind == "type":
            p["value"] = 777
        if kind == "schema":
            broken["schema"] = 3
        if kind == "preset":
            t["presets"]["Speech"]["controls"]["enabled"] = 2
        src = f.root / "broken.json"
        src.write_text(json.dumps(broken))
        r = sp.run(
            [f.base[0], "--import", src, "studio"], env=f.env, capture_output=True
        )
        assert r.returncode and not f.session.exists()
        print("refused", kind, r.stderr[:100])
    f.run(f.base[0], "--import", path, "studio")
    disk = lambda: json.loads(f.session.read_text())
    doc = disk()
    saved = doc["chains"][0]
    a = saved["rack"]
    pid = saved["processors"][1]["id"]
    state = launch(f)["studio"]
    assert a in state["faults"] and not state["catalog"]["lv2_folders"]

    def edit(kind, code=0, **args):
        return f.edit("rack-plugin", json.dumps({kind: args}), allow=(code,))

    edit("lv2_folder", folder=str(bundle), forget=False)
    assert a in f.wait(lambda v: not v["studio"]["scanning"])["studio"]["faults"]
    edit("recover", rack=a)
    f.wait(lambda v: a in v["studio"]["runners"])
    assert disk() == doc
    for i in range(6):
        for name in ["Factory default", "Speech"]:
            before = disk()["revision"]
            edit("apply_preset", rack=a, id=pid, factory=name != "Speech", name=name)
            after = disk()
            p = after["chains"][0]["processors"][1]
            source = p["presets"] if name == "Speech" else p["plugin"]["lv2"]["factory"]
            assert (
                after["revision"] == before + 1
                and p["controls"] == source[name]["controls"]
            )
            assert p["state"] == source[name]["state"]
        print("cold factory and user recall pair", i)
    previous = f.session.with_suffix(".previous.json")
    previous.unlink()
    previous.mkdir()
    before = f.session.read_bytes()
    edit(
        "set", 4, rack=a, id=pid, key=uri + ":vad_threshold", value=0.4, temporary=False
    )
    assert f.session.read_bytes() == before and f.wait()["fault"]
    print("PASS fresh profile, malformed documents, recall and publication refusal")


if __name__ == "__main__":
    with ExitStack() as stack:
        run(stack)
