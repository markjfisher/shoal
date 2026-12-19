"""Run only synthetic hosts and the M0 daemon against an uninstalled build."""

import sys, struct, json
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from age import capture, analyse

build = Path("target/pw-lab/build").resolve()
event = struct.Struct("=8Q")


def collect(f, folder):
    procs = {spec[0][0]: p for p, spec in f.groups.items()}
    procs["server"] = f.server
    mapping = {}
    for i, p in procs.items():
        paths = {
            line.split()[-1]
            for line in Path(f"/proc/{p.pid}/maps").read_text().splitlines()
            if "/libpipewire" in line or "/libspa-" in line
        }
        assert paths and all(Path(path).is_relative_to(build) for path in paths), paths
        mapping[i] = sorted(str(Path(path).relative_to(build)) for path in paths)
        rows = []
        for unit in ("node", "port", "filter", "mix"):
            path = f.root / f"{p.pid}.{unit}"
            if not path.exists():
                continue
            for row in event.iter_unpack(path.read_bytes()):
                if row[0]:
                    rows.append(row)
        assert rows
        (folder / f"{i}.events").write_text(
            "".join(" ".join(map(str, r)) + "\n" for r in sorted(rows))
        )
    (folder / "maps.json").write_text(json.dumps(mapping))


def run(root, n):
    root.mkdir(parents=True)
    failed = False
    for j in range(n):
        folder = root / str(j)
        capture(folder, "dsp", private_build=build, collect=collect)
        r = analyse(folder)
        print(json.dumps(r), flush=True)
        failed |= bool(r["events"] or r["inversions"] or r["xruns"])
    return int(failed)


if __name__ == "__main__":
    assert 0 < int(sys.argv[2]) <= 48
    sys.exit(run(Path(sys.argv[1]), int(sys.argv[2])))
