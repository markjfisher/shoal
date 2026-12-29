"""Exercise the staged service on the private M0 PipeWire instance only."""

import time
import signal
from repatch import ExitStack, Repatch, REMOTE


def setup(doc, _):
    doc["nodes"].extend(
        [
            dict(
                key="source",
                position=None,
                selector={
                    "application": {
                        "id": "org.shoal.miditest",
                        "stream": "EventSource",
                        "class": "Stream/Output/Midi",
                    }
                },
            ),
            dict(
                key="receiver",
                position=None,
                selector={
                    "virtual": {
                        "name": "midi-dump",
                        "class": "Midi/Filter",
                    }
                },
            ),
        ]
    )
    doc["nodes"].append(
        dict(
            key="capture",
            position=None,
            selector={
                "application": {
                    "id": "org.shoal.midireceiver",
                    "stream": "EventReceiver",
                    "class": "Stream/Input/Midi",
                }
            },
        )
    )
    doc["routes"] = [
        dict(
            key="events",
            paused=None,
            output=dict(node="source", port="output_1", channel=None, media="midi"),
            input=dict(node="receiver", port="input", channel=None, media="midi"),
        )
    ]
    doc["routes"].append(
        dict(
            key="copy",
            paused=None,
            output=doc["routes"][0]["output"],
            input=dict(node="capture", port="input_1", channel=None, media="midi"),
        )
    )


with ExitStack() as stack:
    f = Repatch(stack, setup)
    path = f.root / "events.mid"
    # A control change and a long rest. No synth or playback device.
    path.write_bytes(
        bytes.fromhex(
            "4d546864 00000006 0000 0001 0060 4d54726b 00000009 30b00100 b000ff2f00"
        )
    )

    def source():
        return f.start(
            "pw-midiplay",
            "-R",
            REMOTE,
            "--target",
            "0",
            "-P",
            "{ application.id = org.shoal.miditest media.name = EventSource }",
            path,
        )

    def route(state):
        status = f.wait(lambda s: f.route(s, "events")["state"] == state, timeout=4)
        assert status["muted_workers"][0]["pid"] == f.pid
        return f.route(status, "events")["links"]

    assert not route("waiting")
    for i in range(2):
        received = f.root / f"received-{i}.mid"
        receiver = f.start(
            "pw-midirecord",
            "-R",
            REMOTE,
            "--target",
            "0",
            "-P",
            "{ application.id = org.shoal.midireceiver media.name = EventReceiver }",
            received,
        )
        p = source()
        links = route("satisfied")
        assert len(links) == 1 and links[0]["owner"] == "service"
        f.wait(lambda s: f.route(s, "copy")["state"] == "satisfied")
        time.sleep(0.6)
        receiver.send_signal(signal.SIGINT)
        receiver.wait(2)
        assert (
            bytes.fromhex("b00100") in received.read_bytes()
        ), received.read_bytes().hex()
        p.terminate()
        p.wait(2)
        assert not route("waiting")
    # Give an external patcher time to connect while the rule is paused.
    f.edit("pause", "events")
    p = source()
    f.wait(
        lambda s: f.route(s, "copy")["state"] == "waiting"
        and "pw-midiplay:output_1" in f.run("pw-link", "-r", REMOTE, "-o")
    )
    assert not route("paused")
    f.run("pw-link", "-r", REMOTE, "pw-midiplay:output_1", "midi-dump:input")
    f.wait(
        lambda s: any(
            link["state"] == "active" for link in f.route(s, "events")["links"]
        )
    )
    f.edit("resume", "events")
    links = route("satisfied")
    assert len(links) == 1 and links[0]["owner"] == "external"
    f.edit("forget", "events")
    f.stop()
    assert "midi-dump:input" in f.run("pw-link", "-r", REMOTE, "-l")

    print("PASS MIDI arrival, removal and restoration with stable rack worker")
