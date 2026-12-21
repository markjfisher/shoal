"""Trace original attachment sequences only. No intervention in scheduling."""

import gzip
import json
import struct
import sys
from contextlib import ExitStack
from pathlib import Path

import matrix

base = Path("target/d5/edges").resolve()
matrix.out = matrix.live.out = base


def run(case, dest):
    if dest.exists():
        raise FileExistsError(dest)
    assert (base / "build/src/pipewire/libpipewire-0.3.so.0").is_file()
    mode = "service" if case == "mono" else "child"
    matrix.widths[:] = {"mono": [1], "sum": [3], "wide": [1] * 3 + [2] * 6}[case]
    m = dict(mode=mode, quantum=256, seconds=0.2, asym=case == "sum")
    with ExitStack() as stack:
        root, rows, server = matrix.acquire(
            stack, 256, mode, m["seconds"], m, private_build=base / "build"
        )
        m.update(matrix.score(m, root, rows, server))
        logs = {}
        for key, pid in m["pids"].items():
            if key == "manager":
                continue
            for unit in ("node", "send" if key == "server" else "recv"):
                data = (root / f"{pid}.{unit}").read_bytes()
                events = [e for e in struct.iter_unpack("=8Q", data) if e[0]]
                assert events and len(events) < 8192, (key, unit, len(events))
                logs[f"{key}.{unit}"] = events
        with gzip.open(dest, "xt") as f:
            json.dump([m, server, rows, logs], f, separators=(",", ":"))
        print(dest.name, m["verdict"], m["failures"], m["blocked"], flush=True)
        return m["verdict"]


if __name__ == "__main__":
    case = sys.argv[1]
    blocked = False
    count = int(sys.argv[2])
    assert 1 <= count <= 16
    for i in range(count):
        verdict = run(case, base / f"{case}-{i:02}.json.gz")
        if verdict == "failed":
            sys.exit(1)
        blocked |= verdict == "blocked"
    sys.exit(2 if blocked else 0)
