"""Offline, independent reconstruction from trace.h records. No DSP or C oracle calls."""

from collections import Counter
from functools import lru_cache
from pathlib import Path
import json
import struct
import sys

HEADER = struct.Struct("=6Q4I")
PLANE = struct.Struct("=256f")
ZERO = (0.0,) * 256


@lru_cache(maxsize=1024)
def reference(channel, at, wet):
    if channel is None:
        return ZERO
    # Independent integer arithmetic. Only bits 0..25 contribute to the
    # exclusive-or. All levels are exact binary fractions in f32 and f64.
    result = []
    for frame in range(at, at + 256):
        value = frame * 0x9E3779B1 + channel * 0x85EBCA77
        code = (value % 1024) ^ (value // 65536 % 1024)
        level = 1.0 if frame % 4096 == 0 else (code - 512) / 4096
        result.append(level * (-0.5 if wet else 1.0))
    return tuple(result)


def classify(y, channel, at, wet):
    if y == ZERO:
        return "silence"
    if channel is not None:
        for delta in (-256, 256, -1, 1, -512, 512):
            if y == reference(channel, at + delta, wet):
                return f"offset {delta}"
        if y == reference(channel, at, not wet):
            return "wrong gain"
    for lane in range(6):
        if y == reference(lane, at, wet):
            return f"channel {lane}"
    return "mixed or unknown"


def decode(case):
    doc = json.loads((case / "window.json").read_text())
    result = doc["result"]
    links = {(b, y): (a, x) for a, b, x, y in doc["edges"]}

    # Rebuild from the controller’s patch list, without using the C checker's codes.
    def origin(i, j):
        if (i, j) not in links:
            return None
        a, x = links[i, j]
        return x if a == 0 else origin(a, x)

    direct = len(result["nodes"]) == 2
    widths = [(0, 6), (6 if direct else 8, 0), (1, 1), (2, 2), (3, 5)]
    issues = []
    markers = [[] for _ in range(widths[1][0])]
    times = {}
    last = {}
    counts = Counter()
    for node in result["nodes"]:
        i = node["id"]
        ni, no = widths[i]
        data = (case / str(i)).read_bytes()
        stride = HEADER.size + (ni + no) * PLANE.size
        assert len(data) == node["blocks"] * stride
        prev = None
        for off in range(0, len(data), stride):
            at, tick, entry, read, end, finish, flags, driver, epoch, mask = (
                HEADER.unpack_from(data, off)
            )
            assert entry <= read <= end and node["n"] == 256
            times[i, at] = dict(
                entry=entry,
                read=read,
                end=end,
                tick=tick,
                driver=driver,
                epoch=epoch,
                flags=flags,
                finish=finish,
                mask=mask,
            )
            if flags:
                counts[f"flags-{flags}"] += 1
            if finish != at:
                counts["clock_moved"] += 1
            if prev:
                if prev[0] + 256 != at:
                    counts["position_jump"] += 1
                if prev[1:] != (epoch, driver):
                    counts["transition"] += 1
            prev = (at, epoch, driver)
            for lane in range(ni + no):
                output = lane >= ni
                j = lane - ni if output else lane
                if output and (i, j) not in links.values():
                    continue
                ch = j if i == 0 else origin(i, j)
                wet = (i == 1 and not direct) or (output and i != 0)
                y = PLANE.unpack_from(data, off + HEADER.size + lane * PLANE.size)
                if i == 1:
                    markers[j].extend(at + k for k, x in enumerate(y) if abs(x) > 0.2)
                expected = reference(ch, at, wet)
                old = last.get((i, lane))
                last[i, lane] = y
                counts["planes"] += 1
                if y == expected:
                    continue
                bad = sum(not abs(a - b) <= 1e-5 for a, b in zip(y, expected))
                if not bad:
                    continue
                if i == 1:
                    counts["sink_bad"] += bad
                issues.append(
                    dict(
                        node=i,
                        output=output,
                        lane=j,
                        frame=at,
                        bad=bad,
                        kind=classify(y, ch, at, wet),
                        duplicate=y == old,
                    )
                )
    sink = next(x for x in result["nodes"] if x["id"] == 1)
    counts["sink_samples"] = sink["samples"] * widths[1][0]
    counts["c_bad"] = sink["bad"]
    counts["oracle_disagreements"] = int(
        sink["bad"] != counts["sink_bad"]
        or ("markers" in sink and sink["markers"] != markers)
    )
    for (i, at), clock in times.items():
        for parent in {a for (b, _), (a, _) in links.items() if b == i}:
            if (parent, at) not in times:
                continue
            upstream = times[parent, at]
            counts["matched_dependencies"] += 1
            if upstream["entry"] > clock["read"]:
                counts["read_before_producer"] += 1
            if upstream["tick"] != clock["tick"]:
                counts["tick_disagreement"] += 1
    for item in issues:
        i, at = item["node"], item["frame"]
        item["clock"] = times[i, at]
        if not item["output"] and (i, item["lane"]) in links:
            parent, _ = links[i, item["lane"]]
            if (parent, at) in times:
                item["producer"] = times[parent, at]
    return dict(
        case=case.name, failed=(case / "FAILED").exists(), counts=counts, issues=issues
    )


def summarize(group):
    info = json.loads((group / "summary.json").read_text())
    counter = Counter()
    diagnosed = []
    for i in range(info["cycles"]):
        data = decode(group / f"{i:03d}")
        counter.update(data["counts"])
        if data["failed"] or data["issues"] or data["counts"]["oracle_disagreements"]:
            diagnosed.append(data)
    return dict(group=group.name, **info, counts=counter, exceptions=diagnosed)


if __name__ == "__main__":
    failed = False
    for path in sys.argv[1:]:
        summary = summarize(Path(path))
        print(json.dumps(summary))
        failed |= bool(summary["exceptions"])
    sys.exit(int(failed))
