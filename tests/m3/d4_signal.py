"""Pipe-only independent D4 sample, block and meter oracle. No audio server."""

import json, math, os, struct, subprocess as sp
from pathlib import Path
from uuid import UUID

binary = os.environ.get("SHOAL_SERVICE_CLI", "target/debug/shoal")


def f32(x):
    return struct.unpack("f", struct.pack("f", x))[0]


def check(rate):
    r = json.loads(Path("tests/m3/sessions/studio.json").read_text())["racks"][2][
        "plan"
    ]
    for i, port in enumerate(r["inputs"]):
        port["gain_db"] = -3 * i
    sources = [p["port"]["id"] for p in r["inputs"]]
    a, b, c = sources
    mix = r["stages"][1]["id"]
    direct = [[x] for x in sources] + [[mix, b], [], [a]]
    r["outputs"] = [
        dict(
            port=dict(
                id=str(UUID(int=i + 200, version=4)), channel=None, label=f"Channel {i}"
            ),
            trim_db=-6 if i == 3 else 0,
            mute=i == 5,
            bypass=False,
            dry_input=a if i == 3 else None,
            sends=[dict(source=s, coefficient=1) for s in ids],
        )
        for i, ids in enumerate(direct)
    ]
    length = rate // 10
    ramp = (rate + 100) // 200
    holds = [0] * 9
    lanes = [[] for _ in holds]
    total = blocks = windows = 0
    error = meter_error = 0
    sizes = set()
    p = sp.Popen([binary, "--offline-render"], stdin=sp.PIPE, stdout=sp.PIPE, text=True)

    def request(scene="tones", frames=length, generation=1, capture=True):
        p.stdin.write(
            json.dumps(
                dict(
                    plan=r,
                    generation=generation,
                    rate=rate,
                    frames=frames,
                    capture=capture,
                    scene=scene,
                )
            )
            + "\n"
        )
        p.stdin.flush()
        return json.loads(p.stdout.readline())

    # Signed and linear quantities. The three independent direct lanes
    # precede an ordered sum, one empty lane and one permanently muted lane.
    low = 10 ** (-6 / 20)
    g = 10 ** (-3 / 20)
    stage = 10 ** (2 / 20)

    def verify(
        seq,
        scene="tones",
        frames=length,
        start=low,
        end=low,
        transition="trim",
        origin=None,
        duration=ramp,
    ):
        nonlocal total, blocks, windows, error, meter_error
        first = total
        if origin is None:
            origin = first
        result = request(scene, frames)
        assert result["accepted"] == seq and result["start"] == first
        assert result["frames"] == first + frames and result["offline"]
        if first == origin:
            assert result["applied"] == [seq, blocks, first], result["applied"]
        for chunk in result["samples"]:
            n = len(chunk[0])
            sizes.add(n)
            for j in range(n):
                pos = total + j
                raw = []
                for i in range(3):
                    x = f32(
                        math.sin(math.tau * (173 + 86 * i) * (pos % rate) / rate)
                        * (0.25 + i * 0.125)
                    )
                    if scene == "impulse":
                        x = (1.25 if i % 2 == 0 else -1.5) if pos % length == i else 0
                    if (
                        scene == "silence"
                        or scene in ("invalid", "disconnected")
                        and i == 0
                    ):
                        x = 0
                    raw.append(x)
                x, y, z = raw
                t = min(1, (pos - origin + 1) / duration)
                wet = 0.25 * x - 0.5 * stage * low * z + g * y
                val = wet * (start + (end - start) * t)
                new = -x + g * y
                if transition == "map":
                    val = (wet * (1 - t) + new * t) * end
                if transition == "dry":
                    val = new * end * (1 - t) + x * t
                if transition == "mute":
                    val = x * (1 - t)
                want = [
                    f32(v * min(1, (pos + 1) / ramp))
                    for v in [x, g * y, low * z, val, 0, 0]
                ]
                actual = [ch[j] for ch in chunk]
                assert all(map(math.isfinite, actual))
                assert actual[4:] == [0, 0]
                if transition == "mute" and t == 1:
                    assert actual[3] == 0
                if transition == "dry" and t == 1:
                    assert actual[3] == x
                for i, expected in enumerate(raw + want):
                    lanes[i].append(expected)
                    if i >= 3:
                        error = max(error, abs(actual[i - 3] - expected))
            total += n
            if total == origin + ramp:
                assert result["settled"] == [seq, blocks, total - 1], (
                    result["settled"],
                    seq,
                    total,
                    blocks,
                )
            blocks += 1
        assert result["blocks"] == blocks and total == first + frames
        if frames < ramp:
            assert result["settled"][0] < seq
        if total % length == 0:
            windows += 1
            m = result["meters"]
            assert m["window"] == windows
            for i, (xs, l) in enumerate(
                zip(lanes, m["inputs"] + m["outputs"], strict=True)
            ):
                assert len(xs) == length
                peak = max(map(abs, xs))
                holds[i] = max(holds[i], peak)
                rms = math.sqrt(math.fsum(v * v for v in xs) / length)
                meter_error = max(
                    meter_error,
                    abs(peak - l["peak"]),
                    abs(rms - l["rms"]),
                    abs(holds[i] - l["hold"]),
                )
                assert l["over_range"] == (holds[i] > 1)
                xs.clear()
        assert error <= 1e-5 and meter_error <= 1e-5, (rate, seq, error, meter_error)
        return result

    try:
        verify(0)
        o = r["outputs"][3]
        o["trim_db"] = 0
        half = ramp // 2
        verify(1, frames=half, end=1)
        o["trim_db"] = -3
        verify(2, frames=length - half, start=low + (1 - low) * half / ramp, end=g)
        o["sends"][0] = dict(source=a, coefficient=-1)
        verify(3, transition="map", end=g)
        o["bypass"] = True
        verify(4, transition="dry", end=g)
        o["mute"] = True
        verify(5, transition="mute")
        for mode in ["impulse", "silence", "tones", "disconnected", "invalid"]:
            report = verify(5, mode, transition="mute", origin=0)
        assert report["invalid_inputs"] == length and report["invalid_outputs"] == 0
        assert len(sizes) >= 7 and windows == 10
        print(
            "PASS",
            rate,
            "Hz",
            total,
            "frames",
            blocks,
            "blocks",
            windows,
            "windows x 9 lanes, max sample",
            error,
            "meter",
            meter_error,
        )
        if rate == 48000:
            o["mute"] = False
            request()
            fault = request("trip")
            first = fault["first_failure"]
            assert first[2] == "Discontinuity" and first[1] == total + length
            while True:
                assert fault["first_failure"] == first and fault["meters"] is None
                assert fault["failed_blocks"] == fault["blocks"] - first[0]
                assert all(
                    x == 0 for block in fault["samples"] for ch in block for x in ch
                )
                if fault["failed_blocks"] >= 6518:
                    break
                fault = request()
            print(
                "PASS first failure",
                first,
                "latched silent blocks",
                fault["failed_blocks"],
            )
            new = request("silence", generation=2)
            assert new["generation"] == 2 and new["failed_blocks"] == 0
            assert request()["error"] == "stale generation"
            print("PASS explicit generation recovery, old generation rejected")
    finally:
        p.stdin.close()
        assert p.wait(3) == 0


for rate in [44100, 48000, 96000]:
    check(rate)
