"""Isolated default playback, real dispatch retirement, and conservative link loss."""

import os, json, subprocess as sp
import time
from pathlib import Path

from streams import ExitStack, Preview, by, setup, stereo


def dispatched(f, retire):
    gate = f.root / "confirm"
    f.base[0] = Path(os.environ["SHOAL_GUI_CLI"]).resolve()
    f.env["SHOAL_CONFIRM_BARRIER"] = str(gate)
    base = setup(f, False)
    original = f.links()
    gate.touch()
    f.cmd("b")
    end = time.monotonic() + 4
    while not (added := f.links().keys() - original.keys()):
        assert time.monotonic() < end
    (link,) = added
    if retire:
        f.cmd("P")
    else:
        f.link("-d", link)
    assert f.links() == original
    f.cmd("j")
    gate.unlink()
    if retire:
        s = stereo(f, 1)
        assert s["submissions"] == base["submissions"] + 3
        assert original.items() <= f.links().items()
        print("retired after actual dispatch, replacement stereo without Resume")
    else:
        s = f.wait(lambda s: s["routes"][-2]["state"] == "paused")
        assert s["routes"][-2]["reason"].startswith("Unconfirmed")
        assert not s["routes"][-2]["links"]
        print("link-only loss during dispatch remained paused")
        f.edit("resume", "saved-FL")
        stereo(f, 2)
        f.cmd("P")
    f.cmd("C")
    f.wait(lambda s: len(s["links"]) == len(original))


def destinations(f):
    setup(f, False)
    original = f.links()
    f.cmd("J")
    for ch in ("FL", "FR"):
        f.link("browser:monitor_" + ch, "discord_sink:playback_" + ch)
    targeted = f.links()
    s = f.wait(lambda s: len(s["links"]) == len(targeted))
    assert all("explicit" in r["reason"] for r in s["routes"][-2:])
    for _ in range(2):
        f.cmd("b")
        s = f.wait(lambda s: all(r["state"] == "satisfied" for r in s["routes"]))
        g = f.dump()
        nodes = by(g, "Node")
        links = by(g, "Link")
        for r in s["routes"][-2:]:
            (link,) = r["links"]
            source = nodes[links[link["token"]["id"]]["output-node-id"]]["props"]
            assert source["node.name"] == "browser" and not source.get("target.object")
        assert targeted.items() <= f.links().items()
        f.cmd("P")
        f.wait(lambda s: all(r["state"] == "waiting" for r in s["routes"][-2:]))
        assert f.links() == targeted
    f.cmd("C")
    assert f.links() == original
    print(
        "same identity, explicit stereo destination untouched across two default arrivals"
    )


def client_identity(f):
    # Native pw-play puts the process binary on Client, not Node. Supply
    # the adapter in this private runtime only (there is no session policy).
    config = f.root / "player" / "client.conf"
    config.parent.mkdir()
    config.write_text(
        (f.root / "client.conf")
        .read_text()
        .replace(
            "support.* = support/libspa-support",
            "support.* = support/libspa-support audioconvert.* = audioconvert/libspa-audioconvert",
        )
        .replace(
            "context.modules = [",
            "context.modules = [\n    { name = libpipewire-module-adapter }",
        )
    )
    f.doc["nodes"].append(
        dict(
            key="player",
            position=None,
            selector={
                "application": {
                    "class": "Stream/Output/Audio",
                    "id": "process:6:pw-cat:pw-cat",
                    "stream": "-",
                }
            },
        )
    )
    for ch in ("FL", "FR"):
        f.doc["routes"].append(
            dict(
                key="client-" + ch,
                paused=None,
                output=dict(
                    node="player", port="output_" + ch, channel=ch, media="audio"
                ),
                input=dict(
                    node="chrome_sink", port="playback_" + ch, channel=ch, media="audio"
                ),
            )
        )
    f.session.write_text(json.dumps(f.doc))
    f.launch()
    f.edit("activate")
    f.wait(lambda s: len(s["links"]) == 41, timeout=10)
    if not os.environ.get("SHOAL_INSTALLED_TEST"):
        f.edit("owner-arm", allow=(1,))
    for _ in range(2):
        with open("/dev/zero", "rb") as silence:
            p = sp.Popen(
                [
                    "pw-play",
                    "--target",
                    "0",
                    "-P",
                    "{ adapter.auto-port-config = { mode = dsp position = preserve } }",
                    "--channel-map=FL,FR",
                    "--raw",
                    "--channels",
                    "2",
                    "--rate",
                    "48000",
                    "--format",
                    "s16",
                    "-",
                ],
                stdin=silence,
                env=dict(f.env, PIPEWIRE_CONFIG_DIR=config.parent),
            )
        try:
            s = f.wait(
                lambda s: all(r["state"] == "satisfied" for r in s["routes"]), timeout=5
            )
            assert (
                all(w["render_permitted"] for w in s["muted_workers"])
                if "live_studio" in s
                else s["owner_preview"]["armed"]
            ) and len(s["links"]) == 43
        finally:
            p.kill()
            p.wait(3)
        f.wait(
            lambda s: len(s["links"]) == 41
            and all(r["state"] == "waiting" for r in s["routes"][-2:])
        )
    print("native client fallback stereo restored across pw-play restart")


if __name__ == "__main__":
    for case in (
        client_identity,
        destinations,
        lambda f: dispatched(f, True),
        lambda f: dispatched(f, False),
    ):
        with ExitStack() as stack:
            fixture = Preview(stack)
            case(fixture)
            fixture.shutdown()
