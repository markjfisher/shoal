"""Verify the full ten-minute signal recording without retaining PCM in RAM."""

from studio import out, home
import json, gzip, subprocess as sp
from bisect import bisect_right

folder = out / "soak"
m = json.load(gzip.open(folder / "events.gz"))
b = int((folder / "start").read_text())
n = 1024
start = m["source-trace"][b][2]
offset = (start - m["receiver-trace"][0][2]) // n
assert start % n == 0 and offset >= 0
at = [
    str(t - start) for _, _, t in json.loads((folder / "adjustments.json").read_text())
]
times = {w["name"]: w["native"]["first"] // n for w in m["workers"]}
trims = [
    str(r["plan"]["outputs"][0]["trim_db"])
    for r in json.loads((out / "fixture.json").read_text())["racks"][1:4]
]
ref = [
    out / "reference",
    home / "audio/plugins/ladspa/librnnoise_ladspa.so",
    "/usr/lib/ladspa/ZamCompX2-ladspa.so",
    "/usr/lib/ladspa/la_LoudMax64.so",
    *trims,
    str(times["Voice"]),
    str(times["Recording"]),
    str(start // n),
]
with (folder / "source").open("rb") as src:
    src.seek(32 + b * 15 * 4 * n)
    with sp.Popen(ref, stdin=src, stdout=sp.PIPE) as p:
        verdict = sp.run(
            [
                out / "long",
                folder / "source",
                folder / "receiver",
                str(b),
                str(offset),
                *at,
                trims[1],
            ],
            stdin=p.stdout,
        )
        p.stdout.close()
        # Reference has extra captured guard blocks. Close after consuming the entire scored span.
        assert p.wait() in (0, -13)
driver = m["nodes"]["capture"]
starts = [int(t) for k, i, t in m["server"] if k == "S" and i == driver]
completions = [int(t) for k, i, t in m["server"] if k == "C" and i == driver]
base = bisect_right(starts, m["source-trace"][b][0]) - 1
assert base >= 0 and len(starts) > base + 28125
errors = []
for k in range(base, base + 28125):
    a, z = starts[k : k + 2]
    j = bisect_right(completions, a)
    if (
        j >= len(completions)
        or completions[j] >= z
        or completions[j] - a >= n * 1e9 / 48000
    ):
        errors.append(k)
print("driver completion misses", len(errors), errors[:5])
for name, index, mask, col in [("source", b, 32767, 5), ("receiver", offset, 16383, 4)]:
    rows = m[name + "-trace"][index : index + 28125]
    assert not m[name][1] and len(rows) == 28125
    for k, row in enumerate(rows):
        assert (
            starts[base + k] <= row[0] < starts[base + k + 1]
            and row[2] == start + n * k
            and row[3] == n
            and row[col] == mask
            and row[6] == driver
            and row[7:9] == [1, 48000]
            and not row[10]
            and 0 < row[11] < 1e9 * n / 48000
        ), (k, row)
    durations = sorted(row[11] for row in rows)
    print(
        name,
        "callback ns",
        *[durations[int(x * (len(rows) - 1))] for x in (0.5, 0.95, 0.99, 1)]
    )
for w in m["workers"]:
    a = w["native"]
    print(w["name"], a["peak_render_ns"], a["progress"])
    assert (
        w["render_permitted"]
        and not w["fault"]
        and not any(a[k] for k in ("late", "invalid_inputs", "metadata_lost"))
        and not any(
            a["progress"][k] for k in ("jumps", "drops", "xruns", "changes", "wakes")
        )
    )
assert (
    not errors
    and not any(k in ("!", "I") for k, _, _ in m["server"])
    and not any(m["xruns"].values())
)
verdict.check_returncode()
