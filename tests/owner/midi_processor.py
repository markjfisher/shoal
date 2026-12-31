"""Exercise the MIDI-only rack via the staged service on a private graph."""

import signal, sys, time
from repatch import ExitStack, Repatch, REMOTE, studio, deepcopy


def setup(doc, plan):
    rid = plan["id"]
    plan.update(deepcopy(studio["racks"][1]["plan"]))
    plan["id"] = rid
    mid = "d1000000-0000-4000-8000-000000000012"
    out = "d1000000-0000-4000-8000-000000000013"
    plan["midi"] = dict(
        input=dict(id=mid, label="MIDI In", channel=None),
        output=dict(id=out, label="MIDI Out", channel=None),
        instrument=True,
        listen=1,
        send=2,
        transpose=12,
    )
    if "--explicit" in sys.argv:
        plan["midi"]["instrument"] = False
        plan.update(inputs=[], returns=[], outputs=[], stages=[])
        graph = dict(id=rid, inputs=[], outputs=[], nodes=[], cables=[])
        doc.update(schema=8, chains=[dict(rack=rid, processors=[], network=graph)])
    doc["nodes"].append(
        dict(
            key="player",
            position=None,
            selector=dict(
                application=dict(
                    id="org.shoal.miditest",
                    stream="EventSource",
                    **{"class": "Stream/Output/Midi"}
                )
            ),
        )
    )
    doc["nodes"].append(
        dict(
            key="rec",
            position=None,
            selector=dict(
                application=dict(
                    id="org.shoal.midireceiver",
                    stream="EventReceiver",
                    **{"class": "Stream/Input/Midi"}
                )
            ),
        )
    )
    doc["routes"] = [
        dict(
            key="keys",
            paused=None,
            output=dict(node="player", port="output_1", media="midi", channel=None),
            input=dict(
                node=rid,
                port="port-" + mid.replace("-", ""),
                channel=None,
                media="midi",
            ),
        ),
        dict(
            key="mapped",
            paused=None,
            output=dict(
                node=rid,
                port="port-" + out.replace("-", ""),
                channel=None,
                media="midi",
            ),
            input=dict(node="rec", port="input_1", media="midi", channel=None),
        ),
    ]


with ExitStack() as stack:
    f = Repatch(stack, setup)
    path = f.root / "note.mid"
    path.write_bytes(
        bytes.fromhex(
            "4d546864 00000006 0000 0001 0060 4d54726b 00000011 8140903060 00923450 30803000 8300ff2f00"
        )
    )
    output = f.root / "captured.mid"
    receiver = f.start(
        "pw-midirecord",
        "-R",
        REMOTE,
        "--target",
        "0",
        "-P",
        "{ application.id = org.shoal.midireceiver media.name = EventReceiver }",
        output,
    )
    f.start(
        "pw-midiplay",
        "-R",
        REMOTE,
        "--target",
        "0",
        "-P",
        "{ application.id = org.shoal.miditest media.name = EventSource }",
        path,
    )
    f.wait(lambda s: all(r["state"] == "satisfied" for r in s["routes"]))
    time.sleep(1.6)
    receiver.send_signal(signal.SIGINT)
    receiver.wait(2)
    data = output.read_bytes()
    assert (
        bytes.fromhex("913c60") in data
        and bytes.fromhex("813c00") in data
        and b"\x40\x50" not in data
    ), data.hex()
    f.stop()
    print("PASS channel filtering, remap and transpose")
