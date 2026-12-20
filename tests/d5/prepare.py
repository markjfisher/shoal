"""Build private test inputs from accepted M5 fixtures. No audio server."""

import json, os, subprocess as sp, sys, uuid
from array import array
from pathlib import Path

sys.path.insert(0, "tests/m6")
from nested import nested

out = Path("target/d5")
bundle = Path(
    os.getenv("RN_LV2", Path.home() / "audio/plugins/lv2/rnnoise_mono.lv2")
).resolve()
amp = "/usr/lib/ladspa/amp.so"


def reference(data, quantum):
    ref = array(
        "f",
        sp.check_output(
            [
                out / "reference",
                amp,
                bundle / "librnnoise_mono.so",
                str(bundle) + "/",
                "50",
                "0",
                "0.7",
                str(quantum),
            ],
            input=data,
        ),
    )
    reported = ref.pop()
    assert reported == 0
    return ref


def prepare():
    out.mkdir(parents=True, exist_ok=True)
    sp.run(["cc", "tests/m5/reference.c", "-o", out / "reference", "-ldl"], check=True)
    doc = json.loads(Path("target/m5/mixed.json").read_text())
    doc["schema"] = 5
    doc["routes"] = []
    doc["bookmarks"] = []
    j = nested(
        dict(
            plan=doc["racks"][0]["plan"],
            processors=doc["chains"][0]["processors"],
            paths=[amp, str(bundle), amp],
            generation=1,
            rate=48000,
        )
    )
    # Ordered weighted sum through two independent returns.
    root = j["network"]
    edge = root["cables"][-1]
    edge["weight"] = 0.5
    key = str(uuid.uuid4())
    root["nodes"].append(dict(id=key, name="Branch", kind=dict(gain=1.0)))
    root["cables"].extend(
        [
            {"from": edge["from"], "to": [key, 0], "weight": 1.0},
            {"from": [key, 0], "to": edge["to"], "weight": 0.25},
        ]
    )
    doc["chains"][0].update(processors=j["processors"], network=root)
    (out / "voice.json").write_text(json.dumps(doc))
    (out / "job.json").write_text(json.dumps(j))
    import copy

    flat = copy.deepcopy(root)
    child = flat["nodes"][0]["kind"]["rack"]
    nested_child = child["nodes"][0]["kind"]["rack"]
    child["nodes"] = nested_child["nodes"]
    child["cables"] = nested_child["cables"]
    for cable in child["cables"]:
        for side in ("from", "to"):
            if cable[side][0] == nested_child["id"]:
                cable[side][0] = child["id"]
    (out / "flat.json").write_text(json.dumps(flat))
    data = sp.check_output(
        [
            "ffmpeg",
            "-v",
            "error",
            "-i",
            "target/m4/sample.wav",
            "-ar",
            "48000",
            "-f",
            "f32le",
            "pipe:1",
        ]
    )
    data = data[: len(data) // 4096 * 4096]
    (out / "input.f32").write_bytes(data)
    for n in [256, 1024]:
        (out / f"ref{n}.f32").write_bytes(reference(data, n).tobytes())


if __name__ == "__main__":
    prepare()
