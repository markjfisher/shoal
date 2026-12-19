"""Short traced companion to latency.py. Preserve all edges of every trial."""

import json, sys
from pathlib import Path

from lab import ask, clean
from latency import run
from decode import HEADER, PLANE, reference


def capture(f, label, codes):
    result = f.measure(label, 0.04, codes)
    for p in f.groups:
        ask(p, "t")
    case.mkdir()
    (case / "window.json").write_text(json.dumps(result))
    for i in f.nodes:
        (case / str(i)).write_bytes((f.root / f"trace-{i}").read_bytes())
    try:
        clean(result, 48000, 256)
    except AssertionError:
        (case / "FAILED").touch()


def inspect(case):
    # Compare every mono port against the absolute source clock. A negative
    # offset on an input with an aligned producer narrows the affected edge.
    depth = {0: 0, 1: 0, 2: 1, 3: 1, 4: 2, 5: 1, 6: 1, 7: 2, 8: 1}
    r = json.loads((case / "window.json").read_text())
    issues = {}
    for node in r["nodes"]:
        i = node["id"]
        data = (case / str(i)).read_bytes()
        lanes = [("in", depth[i] - int(2 <= i <= 5))] if i else []
        if i in (0, 2, 3, 4, 5):
            lanes.append(("out", depth[i]))
        stride = HEADER.size + len(lanes) * PLANE.size
        assert len(data) == node["blocks"] * stride
        bad = 0
        for k in range(node["blocks"]):
            pos = k * stride
            at = HEADER.unpack_from(data, pos)[0]
            for j, (name, d) in enumerate(lanes):
                y = PLANE.unpack_from(data, pos + HEADER.size + j * PLANE.size)

                def expected(delta):
                    return tuple(
                        x * (-0.5) ** d for x in reference(0, at + delta, False)
                    )

                x = expected(0)
                if y != x:
                    bad += sum(not abs(a - b) <= 1e-5 for a, b in zip(x, y))
                    issue = "previous" if y == expected(-256) else "other"
                    issues.setdefault(f"{i}.{name}.{issue}", []).append(k)
        if i in (1, 6, 7, 8) and bad != node["bad"]:
            issues[f"{i}.checker"] = [bad, node["bad"]]
    return dict(
        case=case.name,
        label=r["label"],
        failed=(case / "FAILED").exists(),
        issues=issues,
    )


if __name__ == "__main__":
    out = Path(sys.argv[1])
    if len(sys.argv) > 2:
        out.mkdir(parents=True)
        for i in range(int(sys.argv[2])):
            for mode in ("child", "local"):
                case = out / f"{mode}-{i:03d}"
                run(256, mode == "local", probe=capture)
    failed = False
    for case in sorted(out.iterdir()):
        row = inspect(case)
        print(json.dumps(row))
        failed |= bool(row["failed"] or row["issues"])
    sys.exit(int(failed))
