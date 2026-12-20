"""Fixed PCM and separate LADSPA host. Never access a sound device."""

import hashlib, json, math, random, subprocess as sp, os, uuid
from pathlib import Path
from array import array
from statistics import mean
from functools import cache

out = Path("target/m4")
host = Path("target/release/shoal-ladspa")
amp = Path("/usr/lib/ladspa/amp.so")
rn = Path(
    os.environ.get("RNNOISE", Path.home() / "audio/plugins/ladspa/librnnoise_ladspa.so")
)
zam = out / "usr/lib/ladspa/ZamComp-ladspa.so"


def pcm(v):
    return array("f", v)


def rms(v):
    return math.sqrt(mean(x * x for x in v))


def err(a, b):
    assert len(a) == len(b) > 0
    v = max(abs(x - y) for x, y in zip(a, b))
    assert v <= 1e-5, v
    return v


@cache
def descriptors(path):
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    print(path.name, digest)
    return json.loads(sp.check_output([host, "probe", path, digest]))


def job(chain, channels=1):
    r = json.loads(Path("tests/m3/sessions/studio.json").read_text())["racks"][
        channels - 1
    ]["plan"]
    ids = [i["port"]["id"] for i in r["inputs"]]
    r["stages"] = []
    for i, o, k in zip(r["inputs"], r["outputs"], ids):
        i["gain_db"] = 0
        o.update(
            sends=[dict(source=k, coefficient=1)],
            trim_db=0,
            mute=False,
            dry_input=None,
            bypass=False,
        )
    q = dict(plan=r, generation=11, rate=48000, processors=[], paths=[])
    for path, label, controls in chain:
        d = next(d for d in descriptors(path) if d["label"] == label)
        q["paths"].append(str(path.resolve()))
        q["processors"].append(
            dict(
                id=str(uuid.uuid4()),
                plugin=d,
                controls=controls,
                inputs=ids + ([None] if path == zam else []),
                outputs=ids,
            )
        )
    return q


def render(q, inputs, fail=False):
    result = [[] for _ in inputs]
    total = foreign = peak = 0
    sizes = set()
    with sp.Popen([host, "render"], stdin=sp.PIPE, stdout=sp.PIPE) as p:
        for pos in range(0, len(inputs[0]), 4800):
            samples = [list(v[pos : pos + 4800]) for v in inputs]
            p.stdin.write((json.dumps(dict(q, samples=samples)) + "\n").encode())
            p.stdin.flush()
            a = json.loads(p.stdout.readline())
            if fail:
                assert "48 kHz" in a["error"] and p.wait(3) != 0
                return
            assert "error" not in a, a.get("error")
            for v, y, w in zip(result, a["output"], a["wet"]):
                err(
                    y,
                    [
                        sample * min(1, (pos + j + 1) / 240)
                        for j, sample in enumerate(w)
                    ],
                )
                v.extend(w)
            total += a["run_ns"]
            foreign += a["foreign_ns"]
            peak = max(peak, a["max_ns"])
            sizes.update(a["sizes"])
        p.stdin.close()
        assert p.wait(3) == 0
    assert {256, 1024, 97, 511, 32, 480} <= sizes
    print(
        "frames",
        len(result[0]),
        "foreign run / Rust wrapper+matrix / peak block us",
        foreign // 1000,
        (total - foreign) // 1000,
        peak // 1000,
    )
    return result, a["readings"]


def reference(paths, x):
    return pcm(
        sp.check_output([out / "reference", *paths], input=pcm(x).tobytes(), timeout=20)
    )


def gain(x=2):
    return amp, "amp_mono", {"p0": x}


def test():
    wave = pcm(0.1 * math.sin(2 * math.pi * 450 * i / 48000) for i in range(48000))
    g = job([gain(4)])
    render(dict(g, rate=44100), [wave], True)
    print("mono error", err(render(g, [wave])[0][0], [4 * x for x in wave]))
    stereo = job([(amp, "amp_stereo", {"p0": 1.27})], 2)
    for side in [0, 1]:
        samples = [wave, [0] * len(wave)][:: 1 - 2 * side]
        y, _ = render(stereo, samples)
        assert not any(y[1 - side])
        print("stereo error", err(y[side], [1.27 * x for x in wave]))
    speech = pcm(
        sp.check_output(
            [
                "ffmpeg",
                "-v",
                "error",
                "-i",
                out / "sample.wav",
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
    print("PCM sha256", hashlib.sha256(x).hexdigest())

    def suppressor(threshold=70, retro=0):
        return job(
            [
                gain(),
                (rn, "noise_suppressor_mono", dict(p2=threshold, p3=500, p4=retro)),
                gain(1.5),
            ]
        )

    q = suppressor()
    ports = q["processors"][1]["plugin"]["ports"]
    assert [p["name"] for p in ports[5:]] == ["Placeholder"] * 2
    assert [(p["min"], p["max"]) for p in ports[2:5]] == [(0, 99), (0, 1000), (0, 200)]
    assert not any("latency" in p["name"].lower() for p in ports)
    y = render(q, [x])[0][0]
    oracle = reference([amp, rn], x)
    print("RNNoise error", err(y, oracle))
    if (out / "voice.json").exists():
        doc = json.loads((out / "voice.json").read_text())
        real = dict(
            q, plan=doc["racks"][0]["plan"], processors=doc["chains"][0]["processors"]
        )
        print("Reopened GUI document error", err(render(real, [x])[0][0], oracle))
    print(
        "noise input/wet, speech wet RMS",
        rms(x[:46000]),
        rms(y[:46000]),
        rms(y[62000:-48000]),
    )
    assert rms(y[:46000]) < rms(x[:46000]) and rms(y[62000:-48000]) > 0.002
    for threshold, retro in [(70, 0), (0, 0), (0, 100)]:
        wet = y if threshold == 70 else render(suppressor(threshold, retro), [x])[0][0]
        if threshold == 0:
            assert y != wet

        # Independent measurement only. Never shift the oracle comparison.
        def cross(d):
            return sum(wet[i + d] * x[i] for i in range(52000, len(x) - 50000, 127))

        best = max(range(11000), key=cross)
        print("measured peak correlation lag", threshold, retro, best, best / 48, "ms")
    z = job(
        [
            (
                zam,
                "ZamComp",
                dict(
                    zip(
                        ["p" + str(i) for i in range(3, 11)],
                        [5, 100, 1, 4, -18, 0, 1, 0],
                    )
                ),
            )
        ]
    )
    doc = out / "compressor.json"
    doc.write_text(json.dumps(z))
    x = pcm(v * a for a in [0.1, 8] for v in wave)
    ref = reference([zam], x)

    def db(y, i):
        return 20 * math.log10(rms(y[i - 12000 : i]) / rms(x[i - 12000 : i]))

    for attempt in range(2):
        y, m = render(json.loads(doc.read_text()), [x])
        print("ZamComp", attempt, m)
        for end in [48000, 96000]:
            a, b = db(y[0], end), db(ref, end)
            print("gain dB", a, b)
            assert abs(a - b) <= 0.1
        assert db(y[0], 96000) < db(y[0], 48000) - 3
        assert next(iter(m.values()))["p11"] > 0
    print("PASS independent offline signal checks")


if __name__ == "__main__":
    test()
