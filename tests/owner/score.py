"""Independent capture replay. Fixed source ordinal and driver role."""

import gzip, json, sys, struct, subprocess
from array import array
from pathlib import Path
from studio import out, home


def samples(folder, name):
    return array("f", gzip.open(folder / (name + ".gz")).read()[32:])


def score(folder, control):
    m = json.load(gzip.open(folder / "events.gz"))
    b = int((folder / "start").read_text())
    s = samples(folder, "source")
    r = samples(folder, "receiver")
    print("first non-silent stimulus ordinal", b)
    assert m["nodes"]["capture"] == m["source-trace"][b][6]
    n = 1024
    begin = m["source-trace"][b][2]
    offset = (begin - m["receiver-trace"][0][2]) // n
    assert offset >= 0
    for name, mask, at, idx in [
        ("source", 32767, b, 5),
        ("receiver", 16383, offset, 4),
    ]:
        assert not m[name][1]
        trace = m[name + "-trace"]
        assert len(trace) >= at + 128
        for i, e in enumerate(trace[at : at + 128]):
            assert (
                e[2] == begin + n * i
                and e[3] == 1024
                and e[idx] == mask
                and e[6] == m["nodes"]["capture"]
                and not e[10]
                and 0 < e[11] < 1e9 * n / 48000
            ), (i, e)
    assert all(v == 0 for v in r[: offset * 14 * n])
    assert all(v == 0 for v in s[: b * 15 * n])
    # External mic volume and master volume in this M0 transport control are unity.
    if not control:
        times = {w["name"]: w["native"]["first"] // n for w in m["workers"]}
        trims = [
            str(r["plan"]["outputs"][0]["trim_db"])
            for r in json.loads((out / "fixture.json").read_text())["racks"][1:4]
        ]
        raw = subprocess.check_output(
            [
                out / "reference",
                home / "audio/plugins/ladspa/librnnoise_ladspa.so",
                "/usr/lib/ladspa/ZamCompX2-ladspa.so",
                "/usr/lib/ladspa/la_LoudMax64.so",
                *trims,
                str(times["Voice"]),
                str(times["Recording"]),
                str(begin // n),
            ],
            input=s[b * 15 * n : (b + 128) * 15 * n].tobytes(),
        )
        ref = array("f", raw)
        print(
            "wet peak",
            max(abs(ref[k * 14 * n + j]) for k in range(128) for j in range(n)),
        )
    # An explicit second feed from the Music source to Games also
    # contributes once more to Master. No reference offsets change.
    if folder.name == "sum":
        master = 10 ** (float(trims[1]) / 20)
        for c in (5, 6):
            active = sum(
                any(s[((b + k) * 15 + c) * n : ((b + k) * 15 + c + 1) * n])
                for k in range(128)
            )
            print("extra lane", c, "nonzero blocks", active)
            assert active > 0
    bad = [0] * 14
    peak = [0] * 14
    first = [None] * 14
    for k in range(128):
        for j in range(n):

            def lane(c):
                return s[((b + k - int(c < 3)) * 15 + c) * n + j] if k or c >= 3 else 0

            for side in [0, 1]:
                mic = lane(0)
                chat = lane(9 + side)
                game = lane(1 + side) + lane(3 + side)
                mix = sum(lane(i + side) for i in range(5, 15, 2)) + game
                exp = [mic, mic, mic + chat, mic + chat, mix, chat, game]
                for a, v in enumerate(exp):
                    ch = a * 2 + side
                    if not control:
                        v = ref[(k * 14 + ch) * n + j]
                    if folder.name == "sum" and a in (4, 6):
                        v += lane(5 + side) * (master if a == 4 else 1)
                    actual = r[((offset + k) * 14 + ch) * n + j]
                    d = abs(v - actual)
                    peak[ch] = max(peak[ch], d)
                    if not d <= (
                        1e-5 if not control else 0 if a in [0, 1, 5] else 1e-6
                    ):
                        bad[ch] += 1
                        if first[ch] is None:
                            first[ch] = [k, j, v, actual]
    print("bad", bad, "peak", peak, "first", first)
    assert not any(bad)
    assert not any(e[0] == "I" for e in m["server"]) and not any(m["xruns"].values())


if __name__ == "__main__":
    score(out / sys.argv[1], sys.argv[1] == "control")
