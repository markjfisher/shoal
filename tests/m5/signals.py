"""A separate direct ABI host, exact lane tests, and unshifted comparisons."""

import random, json, hashlib, subprocess as sp
from mixed import bundle, uri, it
from signal_check import host, amp, pcm, err, render, job, rms

if "--nested" in __import__("sys").argv:
    __import__("sys").path.insert(0, "tests/m6")
    from nested import nested
    from signal_check import render as direct_render

    def render(q, inputs):
        return direct_render(nested(q), inputs)


out = it.OUT
sp.run(["cc", "tests/m5/reference.c", "-o", out / "reference", "-ldl"], check=True)
sp.run(["cc", "-O3", "tests/m5/lag.c", "-o", out / "lag"], check=True)
speech = pcm(
    sp.check_output(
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
)
rng = random.Random(458)
x = pcm(
    v * 0.22 + rng.uniform(-0.006, 0.006)
    for v in [0.0] * 48000 + list(speech) + [0.0] * 48000
)
print("PCM", hashlib.sha256(x).hexdigest())
doc = json.loads((out / "mixed.json").read_text())
q = dict(
    plan=doc["racks"][0]["plan"],
    processors=doc["chains"][0]["processors"],
    paths=list(map(str, [amp, bundle, amp])),
    generation=1,
    rate=48000,
)
t = q["processors"][1]


def compare(g, r, h):
    vals = [g, r, h]
    for suffix, val in zip(
        ["grace_period", "retroactive_grace_period", "threshold"], vals
    ):
        t["controls"][uri + ":vad_" + suffix] = val
    (y,), read = render(q, [x])
    ref = pcm(
        sp.check_output(
            [
                out / "reference",
                amp,
                bundle / "librnnoise_mono.so",
                str(bundle) + "/",
                *map(str, vals),
            ],
            input=x.tobytes(),
        )
    )
    latency = ref.pop()
    print(vals, "max error", err(y, ref), "latency", latency)
    assert read[t["id"]]["latency"] == latency
    assert all(abs(read[t["id"]][k] - v) < 1e-5 for k, v in t["controls"].items())
    print(
        "lag",
        int(
            sp.check_output(
                [out / "lag"],
                input=f"{len(x)}:".encode() + x.tobytes() + pcm(y).tobytes(),
            )
        ),
    )
    return y


baseline = compare(50, 0, 0.7)
assert rms(baseline[:46000]) < rms(x[:46000]) and rms(baseline[62000:-48000]) > 0.002
for alt in [(0, 0, 0.7), (50, 0, 0), (50, 10, 0.7)]:
    wet = compare(*alt)
    assert baseline != wet
for side in [0, 1]:
    j = job([], 2)
    j.update(processors=q["processors"], paths=q["paths"])
    lane = j["plan"]["inputs"][side]["port"]["id"]
    for i in j["processors"]:
        i.update(inputs=[lane], outputs=[lane])
    y, _ = render(j, [x, [0] * len(x)][:: 1 - 2 * side])
    assert not any(y[1 - side])
    print("isolated", side, err(y[side], wet))
print("PASS mixed PCM")
