"""Verify the measured interleavings in preserved cases 8 and 34."""

from pathlib import Path
import sys, json

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from age import analyse, records


def verify(case, src, dst, late):
    def events(i):
        return [
            tuple(map(int, line.split()))
            for line in (case / f"{i}.events").read_text().splitlines()
        ]

    r = analyse(case)
    edge = f"{src}>{dst}"
    assert r["starts"][edge] == 256
    assert not (r["xruns"] or r["inversions"])
    p = events(src)
    q = events(dst)
    server = events("server")
    graph = json.loads((case / "graph.json").read_text())["graph"]
    a, b = [graph[str(i)]["oid"] for i in (src, dst)]

    def first(rows, *prefix):
        return next(row for row in rows if row[1 : 1 + len(prefix)] == prefix)

    source = list(records(case / str(src)))
    sink = list(records(case / str(dst)))
    start = source[0][0][1]
    assert sink[0][0][1] == start + 256
    assert r["events"] == (
        {edge + ".previous": [0, start + 256, len(sink)]} if late else {}
    )
    bind = first(p, 6, 1, 0, 1)[0]
    install = first(p, 11, a, 1)[0]
    scan = first(p, 1, start, 1)
    pub = first(p, 3, start, 0)[0]
    attach = first(p, 10, a, 1)[0]
    assert first(server, 20, a, b)[0] < pub < attach
    if late:
        assert scan[4] == 0xFFFFFFFF and scan[0] < bind < pub < install < attach
    else:
        assert bind < install < scan[0] < pub < attach
    assert not any(row[1:3] == (12, start) for row in p)
    # A single dependency on the producer plus a driver dependency.
    assert first(q, 22, start + 256, b)[4:7] == (1, 2, 0)
    assert first(server, 21, 14, b)[4] == 2
    assert first(p, 1, start + 256, 1)[4:7] == (1 + late, 0, 0)
    assert first(p, 2, start + 256, 1)[4:7] == (1 + late, 0, 1)
    assert bool([e for e in p if e[1:3] == (3, start + 256)]) == (not late)
    for j, (h, x, _) in enumerate(sink, 1):
        at = h[1]
        assert at == start + j * 256
        assert x == source[j - int(late)][2]
        if j >= 2:
            assert first(p, 3, at)[4] == int(late)
        transfer = first(p, 12, at)
        consume = first(q, 31, at)
        assert transfer[3:5] == consume[3:5] == (2, (j - int(late)) % 2)
        assert transfer[0] < consume[0] < h[7]
    print(
        json.dumps(
            dict(
                case=case.name,
                edge=edge,
                frames=start,
                bind_ns=bind,
                install_ns=install,
                scan_ns=scan[0],
                published_ns=pub,
                attach_ns=attach,
                blocks=len(sink),
                age=256 * int(late),
            )
        )
    )


if __name__ == "__main__":
    root = Path(sys.argv[1])
    verify(root / "8", 5, 8, True)
    verify(root / "34", 2, 6, False)
