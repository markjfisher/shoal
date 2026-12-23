"""Real Wayland window, disposable studio, no native audio."""

import sys, json, os, time
from pathlib import Path
from contextlib import ExitStack

sys.path.insert(0, "tests/m4")
from workflow import Fixture, Editor, it, qa, launch, RN
from d3a import resize

it.OUT = Path("target/m5")
it.OUT.mkdir(exist_ok=True)
bundle = Path(
    os.getenv("RN_LV2", Path.home() / "audio/plugins/lv2/rnnoise_mono.lv2")
).resolve()
uri = "https://github.com/werman/noise-suppression-for-voice#mono"


def canonical(doc):
    # Direct serialization uses shortest round-trip decimals. IPC JSON
    # widens binary32 to binary64. Compare exact native float bits.
    import struct

    return json.loads(json.dumps(doc), parse_float=lambda s: struct.pack("f", float(s)))


def check(stack, old):
    f = Fixture(stack)
    f.env["SHOAL_PLUGIN_CONFIG_HOME"] = str(f.root / "profile")
    f.env.pop("LV2_PATH", None)
    f.env["LADSPA_PATH"] = str(RN.parent)
    f.session.unlink()
    f.run(
        f.base[0],
        "--import",
        "target/m4/voice.json" if old else "tests/m4/empty.json",
        "studio",
    )
    it.CLI = f.base[0]
    disk = lambda: json.loads(f.session.read_text())

    def window():
        d = Editor(
            lambda *args: f.start(*args, "--session", f.base[-1], "--attach"),
            qa.display(stack),
            f.env,
            f.socket,
        )
        resize(d, 1920, 1080)
        d.button("rack_enable")
        d.wait(lambda v: v["patching"])
        return d

    def frame():
        d.wait(
            lambda v: v.get("plugin_feedback")
            and v["plugin_feedback"]["frames"] >= 4800
        )

    def inline(index, value):
        rev = disk()["revision"]
        d.text("inline" + index, str(value))

        # The next processor must not move when current feedback expires.
        def positions(v):
            return [
                v["buttons"][k][1] for k in ("instance2", "inline2_0", "offline_mute0")
            ]

        check = index.startswith("1_") and index != "1_0"
        if check:
            baseline = positions(d.view)

        def confirmed(v):
            if check:
                assert positions(v) == baseline, (positions(v), baseline)
            return (
                disk()["revision"] == rev + 1
                and not v["pending"]
                and v.get("plugin_feedback")
            )

        d.send("enter")
        try:
            d.wait(confirmed)
        except AssertionError:
            d.shot("failed")
            raise
        frame()
        assert disk()["revision"] == rev + 1

    def add(label, first=False):
        d.button("plugin_add")
        if label == uri:
            d.text("plugin_folder", str(bundle))
            d.action("add_lv2")
            d.wait(lambda v: not v["racks"]["studio"]["scanning"])
        d.text("plugin_search", "RNNoise" if label == uri else label)
        d.wait(lambda v: "pick_" + label in v["buttons"])
        d.button("pick_" + label)
        if label == uri:
            d.shot("search")
            saved = f.session.read_bytes()
            d.action("upgrade")
            assert f.session.with_suffix(".previous.json").read_bytes() == saved
            assert disk() == dict(
                json.loads(saved), schema=4, revision=json.loads(saved)["revision"] + 1
            )
        if first:
            d.button("plugin_map")
        d.action("plugin_insert")
        frame()

    launch(f)
    f.audit()
    d = window()
    if not old:
        d.button("new_rack")
        d.text("rack_name", "Voice")
        d.button("mono")
        d.apply()
        d.button("rack_back")
    d.button("open_rack0")
    before = disk()
    if old:
        frame()
        assert before["chains"] == json.load(open("target/m4/voice.json"))["chains"]
        d.button("remove1")
        d.action("plugin_remove")
        frame()
    else:
        add("amp_mono", True)
        d.action("offline_mute0")
        frame()
        inline("0_0", 2)
        add("amp_mono")
        inline("1_0", 1.5)
    add(uri)
    d.action("Up2")
    frame()
    saved = disk()
    d.text("inline1_9", "81")
    d.send("escape")
    d.send("frame")
    assert disk() == saved and "inline1_9" in d.view["buttons"]
    x, y = d.view["buttons"]["slider1_9"]
    rack = saved["chains"][0]["rack"]
    d.send(f"down {x} {y}")
    for offset in [20, 40, 60, 90, 100]:
        d.send(f"move {x+offset} {y}")
        assert saved == disk()
    d.wait(lambda v: rack in v["racks"]["studio"]["temporary"])
    assert saved == disk()
    d.send(f"up {x+100} {y}")
    d.wait(lambda v: disk()["revision"] == saved["revision"] + 1 and not v["pending"])
    frame()
    assert disk()["revision"] == saved["revision"] + 1
    inline("1_9", 70)
    inline("1_7", 500)
    inline("1_8", 40)
    d.text("preset_name", "Speech")
    d.action("preset_save")
    frame()
    saved = disk()["chains"]
    d.button("preset_Factory default")
    d.shot("preset")
    d.action("preset_apply")
    frame()
    assert saved != disk()["chains"]
    d.button("preset_Speech")
    d.action("preset_apply")
    frame()
    assert saved == disk()["chains"]
    d.button("control9")
    d.shot("mixed")
    snapshot = disk()
    d.text("plugin_value", "82")
    d.send("enter")
    d.wait(lambda v: disk()["revision"] == snapshot["revision"] + 1 and not v["pending"])
    frame()
    rn = saved[0]["processors"][1]

    def threshold():
        return d.view["plugin_feedback"]["readings"][rn["id"]][uri + ":vad_threshold"]

    d.wait(lambda v: v.get("plugin_feedback") and abs(threshold() - 0.82) < 1e-5)
    d.action("graph_undo")
    frame()
    d.wait(lambda v: v.get("plugin_feedback") and abs(threshold() - 0.70) < 1e-5)
    assert disk()["chains"] == snapshot["chains"]
    d.button("control9")
    d.send("frame")
    doc = disk()
    assert all(before[k] == doc[k] for k in ("nodes", "routes", "bookmarks"))
    for side in ("inputs", "outputs"):
        assert (
            before["racks"][0]["plan"][side][0]["port"]
            == doc["racks"][0]["plan"][side][0]["port"]
        )
    d.send("scale125")
    d.wait(lambda v: v["scale"] == 1.25)
    d.shot("large")
    inline("1_8", 0)
    resize(d, 1920, 680)
    y = d.view["buttons"]["preset_name"][1]
    d.send("move 1340 500")
    d.send("wheel -6")
    d.wait(lambda v: v["buttons"]["preset_name"][1] < y)
    d.shot("scroll")
    resize(d, 1920, 1080)
    doc = disk()
    d.close()
    f.stop()
    for n in range(2):
        if n:
            f.env["SHOAL_TEST_SHIFT_URIDS"] = "1"
        st = launch(f)
        assert st["studio"]["catalog"]["lv2_folders"] == [str(bundle)]
        assert st["service"] == "inactive" and st["submissions"] == 0
        d = window()
        d.button("open_rack0")
        frame()
        d.button("expand1")
        frame()
        assert doc == disk()
        assert canonical(doc) == canonical(f.call("studio-document")["document"])
        assert canonical(doc["chains"]) == canonical(d.view["racks"]["chains"])
        t = doc["chains"][0]["processors"][1]
        assert t["state"] and t["plugin"]["label"] == uri
        for k, x in t["controls"].items():
            assert abs(d.view["plugin_feedback"]["readings"][t["id"]][k] - x) < 1e-5
        d.shot("reopen")
        d.close()
        f.stop()
    assert not f.audit()
    out = it.OUT / ("upgraded.json" if old else "mixed.json")
    out.unlink(missing_ok=True)
    f.run(f.base[0], "--export", "studio", out.resolve())
    assert json.loads(out.read_text()) == doc and str(bundle) not in out.read_text()
    print("PASS mixed GUI", old, doc["revision"])


if __name__ == "__main__":
    for old in [False, True]:
        with ExitStack() as stack:
            check(stack, old)
