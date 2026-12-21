"""Offline archive of actual PCM, independent reference and driver events."""

from array import array
from pathlib import Path
from tempfile import TemporaryDirectory
from math import ceil
import json, sys, tarfile, zlib

from contract import score, signal, reference, FRAMES

folder = Path("docs/reports/D5-native")
archive = folder / "captures.tar.xz"


def save():
    root = Path("target/d5/contract")
    speech = (root.parent / "input.f32").read_bytes()
    with TemporaryDirectory() as td:
        tmp = Path(td)
        (tmp / "speech").write_bytes(speech)
        for p in sorted(root.iterdir()):
            if not (p / "trace.json").exists():
                continue
            dest = tmp / p.name
            dest.mkdir()
            meta = json.loads((p / "trace.json").read_text())
            (dest / "trace.json").write_bytes((p / "trace.json").read_bytes())
            (dest / "original.json").write_bytes((p / "score.json").read_bytes())
            for name in (
                "input",
                "output",
                "generator",
                "direct",
                "witness",
                "mic",
                "discord",
            ):
                if (p / name).exists():
                    (dest / name).write_bytes(zlib.decompress((p / name).read_bytes()))
            if meta["mixed"]:
                s = signal(meta["seed"], 0, FRAMES, array("f", speech))
                (dest / "ref").write_bytes(
                    reference(s.tobytes(), meta["quantum"]).tobytes()
                )
        with tarfile.open(archive, "x:xz") as tar:
            tar.add(tmp, arcname="cases")


def stats(d, m, scorecard):
    n = m["quantum"]
    output = array("f", (d / "output").read_bytes())
    t = m["traces"]
    ticks = {(a["driver"], a["clock_ns"]): i for i, a in enumerate(t["generator"])}
    detail = {}
    for name, (first, end) in scorecard["obligations"].items():
        indices = [ticks.get((a["driver"], a["clock_ns"])) for a in t[name]]
        data = array("f", (d / name).read_bytes())
        missed = sorted(set(range(first, end)) - set(indices))
        detail[name] = dict(missing=missed)
        if name == "mic":
            # Diagnostic only. Neither offset enters the score.
            assert first >= 1 and end <= len(output) // n
            prev = output[(first - 1) * n : (end - 1) * n]
            detail[name].update(
                first_zero=not any(data[:n]),
                first_previous=data[:n] == prev[:n],
                rest_previous=data[n:] == prev[n:],
            )
    events = m["server"]
    times = []
    for r in t["generator"][: FRAMES // n]:
        start = max(
            at
            for kind, i, at in events
            if kind == "S" and i == r["driver"] and at <= r["ns"]
        )
        kind, finish = next(
            (kind, at)
            for kind, i, at in events
            if kind in ("C", "I", "S") and i == r["driver"] and at > start
        )
        if kind == "C":
            times.append((finish - start) / 1000)
    times.sort()
    cycles = [round(times[ceil(p * len(times)) - 1], 3) for p in [0.5, 0.95, 0.99, 1]]
    cpu = (
        (m["finish"]["rack"][0] - m["start"]["rack"][0])
        * 1e11
        / (m["elapsed_ns"] * m.get("ticks_per_second", 100))
    )
    return dict(
        edges=detail,
        cycle_us=cycles,
        completed=len(times),
        rss_kib=m["finish"]["rack"][1] // 1024,
        cpu_percent=round(cpu, 3),
        load=m["load"],
    )


def replay():
    results = {}
    with TemporaryDirectory() as td, tarfile.open(archive) as tar:
        tar.extractall(td, filter="data")
        tmp = Path(td) / "cases"
        speech = array("f", (tmp / "speech").read_bytes())
        for d in sorted(tmp.iterdir()):
            if not d.is_dir():
                continue
            m = json.loads((d / "trace.json").read_text())
            pcm = signal(m["seed"], 0, 240000, speech)
            ref = array("f", (d / "ref").read_bytes()) if m["mixed"] else None
            with TemporaryDirectory() as scratch:
                work = Path(scratch)
                for p in d.iterdir():
                    if p.name not in ("ref", "original.json"):
                        raw = p.read_bytes()
                        (work / p.name).write_bytes(
                            raw if p.suffix else zlib.compress(raw)
                        )
                result = score(work, pcm, wet_reference=ref)
            original = json.loads((d / "original.json").read_text())
            assert result["verdict"] == original["verdict"]
            result.update(stats(d, m, result))
            results[d.name] = result
            print(
                d.name,
                result["verdict"],
                result["failures"],
                result["blocked"],
                result["edges"],
            )
        assert len(results) == 8
    if "--save" in sys.argv:
        (folder / "results.json").write_text(json.dumps(results, indent=2) + "\n")
    else:
        assert results == json.loads((folder / "results.json").read_text())
    print("Archived verdicts reproduced. Live acceptance remains failed.")


if __name__ == "__main__":
    if "--save" in sys.argv:
        save()
    replay()
