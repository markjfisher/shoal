"""Sample only the nominated private preview process tree."""

from pathlib import Path
import json, sys, os, time


def row(pid):
    root = Path("/proc") / str(pid)
    stat = (root / "stat").read_text().split()
    rss = int((root / "statm").read_text().split()[1]) * os.sysconf("SC_PAGE_SIZE")
    return (
        int(stat[21]),
        (int(stat[13]) + int(stat[14])) / os.sysconf("SC_CLK_TCK"),
        rss,
    )


parent = Path("/proc") / str(int(sys.argv[1]))
assert b"SHOAL_D5_PRIVATE=/tmp/shoal-" in (parent / "environ").read_bytes()
children = (parent / "task" / parent.name / "children").read_text().split()
pids = [parent.name] + [
    p for p in children if (Path("/proc") / p / "exe").resolve().name == "shoal-ladspa"
]
assert len(pids) == 6
start = time.monotonic()
baseline = {p: row(p) for p in pids}
while time.monotonic() - start < 360:
    time.sleep(10)
    rows = {p: row(p) for p in pids}
    assert all(rows[p][0] == baseline[p][0] for p in pids)
    elapsed = time.monotonic() - start
    print(
        json.dumps(
            dict(
                seconds=elapsed,
                processes={
                    p: [100 * (rows[p][1] - baseline[p][1]) / elapsed, rows[p][2]]
                    for p in pids
                },
            )
        ),
        flush=True,
    )
