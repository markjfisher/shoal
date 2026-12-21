"""Read the retained /256 capture. Never use callback arrival to align audio."""

import gzip
import json
from pathlib import Path

root = Path("docs/reports/D5-activation")


def capture(name):
    with gzip.open(root / f"activation-{name}.json.gz") as f:
        return json.load(f)


def explain(m):
    starts = [t for k, d, t in m["server"] if k == "S"]
    src = m["rows"]["generator"]
    source = m["first"]["generator"][0]
    assert not m["blocked"] and all(r["duration"] == 256 for r in src)
    for name, (node, active, owed, position) in m["first"].items():
        if name == "generator":
            continue
        assert owed == sum(t < active for t in starts)
        first, rem = divmod(position - src[0]["position"], 256)
        assert not rem and starts[first] <= m["rows"][name][0]["ns"] < starts[first + 1]
        desc = [name, node, owed, first, m["windows"][name]["wrong"]]
        client = m.get("client", {}).get("node")
        if client:

            def events(tag):
                return [
                    t
                    for t, k, u, v, *_ in client
                    if k == tag and (u, v) == (source, node)
                ]

            (added,) = events(20)
            triggers = [t for t in events(23) if t >= starts[owed]]
            assert starts[first] <= triggers[0] < starts[first + 1]
            desc.extend([added - starts[owed], triggers[0] - starts[owed]])
        for j in range(owed, first):
            # Driver sees a synchronous receiver with two obligations. It
            # triggers that peer, but one dependency remains at next reset.
            window = [
                e for e in m["internal"] if e[3] == node and e[2] == src[j]["driver"]
            ]
            resets = [e for e in window if e[1] == 21]
            assert any(
                t <= starts[j] and required == 2 for t, _, _, _, required, *_ in resets
            )
            assert any(
                starts[j] <= t < starts[j + 1] and tag == 23 for t, tag, *_ in window
            )
            assert any(
                starts[j] < t < starts[j + 1] and required == 2 and pending == 1
                for t, _, _, _, required, pending, *_ in resets
            )
        if first != owed or name == "rx14":
            print(*desc)


if __name__ == "__main__":
    print(
        "receiver node owed first incorrect [producer activation / trigger ns from owed start]"
    )
    for name in ("0", "producer-0"):
        explain(capture(name))
    for i in range(12):
        m = capture(f"small-{i}")
        assert m["verdict"] == "passed"
        explain(m)
    print("12 four-receiver controls aligned")
