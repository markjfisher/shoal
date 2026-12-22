"""Generate the local owner session from verified settings. No routing."""

import os, hashlib, json, math, subprocess as sp, uuid
from xml.etree import ElementTree as ET
from pathlib import Path

out = Path("target/owner").resolve()
voice_profile = os.environ.get("SHOAL_OWNER_VOICE") == "1"
if voice_profile:
    out = out / "voice"
    if os.environ.get("SHOAL_OWNER_ROUTING") == "1":
        out = out.parent / ("streams" if os.environ.get("SHOAL_OWNER_STREAMS") == "1" else "routing")
if os.environ.get("SHOAL_OWNER_DAILY") == "1":
    out = Path("target/owner/daily").resolve()
if os.environ.get("SHOAL_INSTALLED_TEST"):
    out = Path(os.environ["SHOAL_INSTALLED_TEST"]).resolve()
    voice_profile=True
home = Path.home()
buses = "games music desktop discord slack chrome".split()
sides = ("FL", "FR")


def uid(name):
    return str(uuid.uuid5(uuid.NAMESPACE_URL, "shoal:owner:archy:" + name))


def settings():
    root = ET.parse(home / ".config/audio/main-archy.carxp")
    plugins = {p.findtext("Info/Name"): p for p in root.findall("Plugin")}

    def gain(p):
        value = p.findtext("Data/Parameter/Value")
        actual = float(sp.check_output([out / "gain", p.findtext("Info/URI"), value]))
        assert abs(actual - float(value)) < 1e-4
        volume = float(p.findtext("Data/Volume") or 1)
        print(
            p.findtext("Info/Name"),
            "measured",
            actual,
            "host",
            volume,
            "combined dB",
            20 * math.log10(actual * volume),
        )
        return round(20 * math.log10(float(value) * volume), 5)

    trims = [
        gain(plugins[k]) for k in ["Line 4-5 Gain", "Master Gain", "Discord Mic Reduce"]
    ]
    voice = ET.fromstring(
        plugins["mic-boost-rn"].findtext("Data/CustomData/Value").strip()
    ).findall("Plugin")
    gain(voice[0])
    gain(voice[2])
    assert [float(p.findtext("Value")) for p in voice[1].findall("Data/Parameter")][
        :3
    ] == [80, 302, 0]
    return trims


def studio(private, trims):
    doc = json.loads(Path("tests/m4/empty.json").read_text())
    doc.update(uuid=uid("fixture" if private else "desktop"), revision=1)

    def node(key, selector):
        doc["nodes"].append(dict(key=key, selector=selector, position=None))
        return key

    def hw(side):
        role = "pro-" + side + "-0"
        prefix = "alsa_" + side + ".usb-"
        dev = os.environ["SHOAL_CLARETT"]
        return dict(
            hardware=dict(
                device=dev,
                profile=role,
                role=prefix + dev + "-00." + role,
                **{"class": "Audio/Source" if side == "input" else "Audio/Sink"},
            )
        )

    cap = node(
        "capture",
        (
            dict(
                hardware={
                    "device": "SHOAL-FIXTURE-01",
                    "profile": "pro-audio",
                    "role": "capture",
                    "class": "Audio/Source/Virtual",
                }
            )
            if private
            else hw("input")
        ),
    )
    if private:
        playback = [
            node(
                "app" + str(i),
                dict(
                    application={
                        "id": "org.shoal.fixture",
                        "stream": "app" + str(i),
                        "class": "Stream/Output/Audio",
                    }
                ),
            )
            for i in range(2)
        ]
    else:
        playback = [node("playback", hw("output"))] * 2
    for key in [
        b + "_sink"
        for b in buses + ["master", "recorder", "mic", "discord_mic", "transcribe"]
    ] + ["master_gain_input", "master_gain_output"]:
        cls = (
            "Audio/Source/Virtual"
            if key in ("mic_sink", "discord_mic_sink", "transcribe_sink")
            else "Audio/Source" if key == "master_gain_output" else "Audio/Sink"
        )
        node(key, dict(virtual={"name": key, "class": cls}))

    def rack(name, trim=0, plugins=()):
        key = node(uid(name), dict(rack=dict(id=uid(name))))

        def port(side, ch):
            return dict(
                id=uid(name + side + ch),
                label=side + " " + ch,
                channel=ch if ch in sides else None,
            )

        ins = [
            dict(port=port("In", ch), gain_db=0)
            for ch in (["Mic"] if name == "Voice" else sides)
        ]
        ids = [i["port"]["id"] for i in ins]
        outs = [
            dict(
                port=port("Out", ch),
                sends=[dict(source=ids[i % len(ids)], coefficient=1)],
                mute=False,
                bypass=False,
                trim_db=trim,
                dry_input=None,
            )
            for i, ch in enumerate(sides)
        ]
        doc["racks"].append(
            dict(name=name, plan=dict(id=key, inputs=ins, outputs=outs, stages=[]))
        )
        processors = []
        for path, label, params in plugins:
            f = Path(path)
            data = json.loads(
                sp.check_output(
                    [
                        out / "shoal-ladspa",
                        "probe",
                        f,
                        hashlib.sha256(f.read_bytes()).hexdigest(),
                    ]
                )
            )
            d = next(p for p in data if p["name"] == label)
            controls = {f"p{i}": x for i, x in params.items()}
            processors.append(
                dict(
                    id=uid(label),
                    plugin=d,
                    inputs=ids + ([None] if label == "ZamCompX2" else []),
                    outputs=ids,
                    controls=controls,
                )
            )
        if processors:
            doc["chains"].append(dict(rack=key, processors=processors))

        def end(p):
            port = p["port"]
            return dict(
                node=key,
                port="port-" + port["id"].replace("-", ""),
                media="audio",
                channel=port["channel"],
            )

        return list(map(end, ins)), list(map(end, outs))

    def link(a, b):
        doc["routes"].append(
            dict(
                key="route-" + str(len(doc["routes"]) + 1),
                output=a,
                input=b,
                paused=None,
            )
        )

    def ep(k, role, ch):
        return dict(node=k, port=role + "_" + ch, channel=ch, media="audio")

    voice_plugins = [
        (
            home / "audio/plugins/ladspa/librnnoise_ladspa.so",
            "Noise Suppressor for Voice (Mono)",
            {2: 80, 3: 302, 4: 0},
        )
    ]
    if voice_profile:
        # Apply gain before the limiter. Keep both wet output trims at unity.
        voice_plugins.insert(
            0, ("/usr/lib/ladspa/amp.so", "Mono Amplifier", {0: 10 ** (12 / 20)})
        )
        voice_plugins.append(
            ("/usr/lib/ladspa/la_LoudMax64.so", "LoudMax Mono", {0: -13, 1: -3, 2: 1})
        )
    mic, wet = rack("Voice", plugins=voice_plugins)
    line, game = rack("Line", trims[0])
    master, main = rack("Master", trims[1])
    reduce, quiet = rack("Chat mic", trims[2])
    mix, fx = rack(
        "Recording",
        plugins=[
            (
                "/usr/lib/ladspa/ZamCompX2-ladspa.so",
                "ZamCompX2",
                {
                    5: 10,
                    6: 202.25487,
                    7: 3.4,
                    8: 2.51421,
                    9: -24.59998,
                    10: 4.8,
                    11: 1,
                    12: 0,
                    13: 0,
                },
            ),
            (
                "/usr/lib/ladspa/la_LoudMax64.so",
                "LoudMax Stereo",
                {0: -3.1034484, 1: -1.1293436, 2: 0},
            ),
        ],
    )
    link(ep(cap, "capture", "AUX0"), mic[0])
    for i, ch in enumerate(sides):

        def e(k, role):
            return ep(k, role, ch)

        def output(n):
            return (
                e(playback[n], "input")
                if private
                else ep("playback", "playback", f"AUX{2*n+i}")
            )

        for dest in ["mic_sink", "discord_mic_sink"]:
            link(wet[i], e(dest, "input"))
        link(ep(cap, "capture", f"AUX{i+1}"), line[i])
        link(game[i], e("games_sink", "playback"))
        for bus in buses:
            link(e(bus + "_sink", "monitor"), e("master_sink", "playback"))
        link(e("master_sink", "monitor"), e("master_gain_input", "playback"))
        link(e("master_gain_output", "monitor" if private else "capture"), master[i])
        link(main[i], output(0))
        link(e("discord_mic_sink", "capture"), reduce[i])
        link(quiet[i], mix[i])
        link(e("discord_sink", "monitor"), mix[i])
        link(e("discord_sink", "monitor"), output(1))
        link(fx[i], e("recorder_sink", "playback"))
        link(fx[i], e("transcribe_sink", "input"))
    return doc


if __name__ == "__main__":
    trims = settings()
    for private in ((True,) if os.environ.get("SHOAL_INSTALLED_TEST") else (True, False)):
        doc = studio(private, trims)
        f = out / ("fixture.json" if private else "studio.json")
        f.write_text(json.dumps(doc, indent=2) + "\n")
        sp.run([out / "shoal", "--validate", f], check=True)
        print(f.name, len(doc["routes"]), hashlib.sha256(f.read_bytes()).hexdigest())
