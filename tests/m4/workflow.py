"""Wayland interactions with the private coordinator, no native worker."""

from pathlib import Path
from contextlib import ExitStack
import sys, json, os, signal, tempfile

sys.path.insert(0, "tests/m3")
from d2 import Fixture, Editor, it, qa

it.OUT = Path("target/m4")
it.OUT.mkdir(exist_ok=True)
RN = Path(
    os.environ.get("RNNOISE", Path.home() / "audio/plugins/ladspa/librnnoise_ladspa.so")
).resolve()


def launch(f):
    f.p = f.start(*f.base, "serve-studio", str(f.server.pid), "--edit")
    return f.wait(lambda s: not s["studio"]["scanning"], timeout=20)


def check(stack, profile):
    f = Fixture(stack)
    f.env["SHOAL_PLUGIN_CONFIG_HOME"] = profile
    f.session.unlink()
    f.run(f.base[0], "--import", "tests/m4/empty.json", "studio")
    it.CLI = f.base[0]

    def window():
        d = Editor(
            lambda *args: f.start(*args, "--session", f.base[-1], "--attach"),
            qa.display(stack),
            f.env,
            f.socket,
        )
        d.button("rack_enable")
        d.wait(lambda v: v["patching"])
        return d

    def disk():
        return json.loads(f.session.read_text())

    s = launch(f)
    print(s["studio"]["catalog"]["diagnostics"])
    assert not any(r["pid"] for r in s["muted_workers"])
    f.audit()
    d = window()
    d.button("new_rack")
    d.text("rack_name", "Voice")
    d.button("mono")
    d.shot("create")
    d.apply()
    d.wait(lambda v: len(v["racks"]["workers"]) == 1)
    before = disk()
    rack = before["racks"][0]["plan"]["id"]
    d.button("rack_back")
    d.button("open_rack0")

    def frame():
        d.wait(
            lambda v: v.get("plugin_feedback")
            and v["plugin_feedback"]["frames"] >= 4800
        )

    def insert(label, first=False):
        d.button("plugin_add")
        if label.startswith("noise"):
            d.text("plugin_folder", str(RN.parent))
            d.action("add_folder")
            d.wait(lambda v: not v["racks"]["studio"]["scanning"])
        d.text("plugin_search", "RNNoise" if label.startswith("noise") else label)
        d.wait(lambda v: "pick_" + label in v["buttons"])
        d.button("pick_" + label)
        if first:
            d.button("plugin_map")
        if label.startswith("noise"):
            d.shot("discover")
        d.action("plugin_insert")
        frame()

    def target(n, x):
        rev = disk()["revision"]
        d.button("control" + str(n))
        d.send("frame")
        d.text("plugin_value", str(x))
        d.send("enter")
        d.wait(lambda v: disk()["revision"] == rev + 1 and not v["pending"])
        frame()

    insert("amp_mono", True)
    d.action("offline_mute0")
    frame()
    target(0, 2)
    insert("noise_suppressor_mono")
    target(2, 70)
    target(3, 500)
    target(4, 0)
    insert("amp_mono")
    target(0, 1.5)
    saved = disk()
    d.text("plugin_value", "3")
    d.send("escape")
    d.send("frame")
    assert disk() == saved
    d.action("Up2")
    frame()
    assert (
        disk()["chains"][0]["processors"][2]["plugin"]["label"]
        == "noise_suppressor_mono"
    )
    d.action("Down1")
    frame()
    insert("amp_mono")
    d.button("remove3")
    d.action("plugin_remove")
    frame()
    d.button("instance1")
    d.button("control2")
    d.shot("chain")
    doc = disk()
    assert doc["chains"] == saved["chains"]
    assert [x["controls"] for x in doc["chains"][0]["processors"]] == [
        {"p0": 2},
        {"p2": 70, "p3": 500, "p4": 0},
        {"p0": 1.5},
    ]
    assert all(before[k] == doc[k] for k in ("nodes", "routes", "bookmarks"))
    assert all(
        before["racks"][0]["plan"][side][0]["port"]
        == doc["racks"][0]["plan"][side][0]["port"]
        for side in ("inputs", "outputs")
    )
    d.close()
    pid = f.wait()["studio"]["runners"][rack]["pid"]
    for i in range(3):
        if i:
            f.stop()
            launch(f)
        d = window()
        d.button("open_rack0")
        frame()
        v = f.wait()
        f.check(v)
        assert (
            v["service"] == "inactive"
            and v["submissions"] == 0
            and not v["muted_workers"][0]["pid"]
        )
        assert (
            v["revision"] == doc["revision"]
            and v["studio"] == d.view["racks"]["studio"]
        )
        assert (
            f.call("studio-document")["document"] == disk() == doc
            and doc["chains"] == d.view["racks"]["chains"]
        )
        assert (v["studio"]["runners"][rack]["pid"] == pid) == (i == 0)
        if i == 2:
            d.shot("reopen")
            # Fault and recovery stay separate from the saved chain.
            current = v["studio"]["runners"][rack]
            os.kill(current["pid"], signal.SIGKILL)
            d.wait(
                lambda view: "plugin_recover" in view["buttons"]
                and not view.get("plugin_feedback")
            )
            d.shot("failed")
            d.action("plugin_recover")
            frame()
            assert d.view["plugin_feedback"]["generation"] > current["generation"]
            assert doc == disk()
            export = f.root / "voice.json"
            f.run(f.base[0], "--export", "studio", export)
            assert json.loads(export.read_bytes()) == doc
            (it.OUT / "voice.json").write_bytes(export.read_bytes())
        d.close()
    assert not f.audit()
    f.stop()
    assert str(RN.parent).encode() not in export.read_bytes()
    print("PASS GUI from empty · order, leases, recall ×3, zero native submissions")


def reopen(profile, trusted, forget=False):
    with ExitStack() as stack:
        f = Fixture(stack)
        f.env["SHOAL_PLUGIN_CONFIG_HOME"] = profile
        f.session.unlink()
        f.run(f.base[0], "--import", it.OUT / "voice.json", "studio")
        saved = f.session.read_bytes()
        rack = json.loads(saved)["racks"][0]["plan"]["id"]
        state = launch(f)["studio"]
        if trusted:
            assert state["catalog"]["folders"] == [str(RN.parent)]
            assert rack in state["runners"] and not state["faults"]
        else:
            assert not state["catalog"]["folders"]
            assert rack not in state["runners"] and rack in state["faults"]
        if forget:
            f.edit(
                "rack-plugin", json.dumps({"forget_folder": {"folder": str(RN.parent)}})
            )
            state = f.wait(lambda s: not s["studio"]["scanning"])["studio"]
            assert not state["catalog"]["folders"] and rack in state["faults"]
        assert f.session.read_bytes() == saved
        f.stop()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as profile:
        with ExitStack() as stack:
            check(stack, profile)
        reopen(profile, True)
        other = Path(profile) / "fresh"
        reopen(other, False)
        assert not other.exists()
        reopen(profile, True, forget=True)
        reopen(profile, False)
        print(
            "PASS trusted folders survived fixture deletion, fresh profile stayed untrusted, forget persisted"
        )
