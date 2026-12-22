"""Check each independent cycle, never rebase on PCM. A gap is not proof of silence."""

import gzip
import json
import sys
from score import out, samples
from bisect import bisect_right
from collections import Counter


def obligations(m, driver, starts, base, end, late):
    """Require per-cycle pre-recovery evidence, including the downstream chain."""
    events = [(k, i, int(t)) for k, i, t in m["server"]]
    assert not any(k == "!" for k, _, _ in events)
    assert not any(m["xruns"].values())
    assert all(i == driver for k, i, _ in events if k == "I")
    missed = [bisect_right(starts, t) - 1 - base for k, i, t in events if k == "I"]
    assert set(late) <= set(missed)
    if m["kind"] != 2:
        assert not missed
    if not m["kind"]:
        return
    old = m["before"]
    victim, peer = [w["binding"]["node"]["id"] for w in old["muted_workers"]]
    edges = {l["from"][0]["id"]: l["to"][0]["id"] for l in old["links"]}
    downstream = edges[victim]
    witness = edges[downstream]
    independent = {peer, edges[peer], edges[edges[peer]]}
    independent.update(
        l["from"][0]["id"] for l in old["links"] if l["to"][0]["id"] == driver
    )
    target_ids = {r["links"][0]["token"]["id"] for r in old["routes"][:2]}
    assert {i for k, i, t in events if k == "R"} == target_ids
    assert all(i in target_ids for k, i, t in events if k == "P")
    detached = max(t for k, i, t in events if k == "R")
    injection = starts[base + 25]
    assert injection < detached < m["restart"] < m["rearm"]
    assert detached - injection <= 5e9
    assert any(detached < t < m["restart"] for t in starts)
    print(
        "fault origin ns",
        injection,
        "last old link removed ms",
        (detached - injection) / 1e6,
    )
    assert all(
        w["pid"] is None and w["state"] == "quarantined"
        for w in [m[k]["muted_workers"][0] for k in ("incident", "detached")]
    )
    assert not any(
        n["node"] == old["muted_workers"][0]["binding"]["node"]
        for n in m["detached"]["nodes"]
    )
    journal = [r for r in m["edges"] if r[1] == 25]
    if m["kind"] == 2:
        assert m["incident"]["muted_workers"][0]["fault"] == "Callback watchdog"
        assert missed and missed == list(range(25, 25 + len(missed)))
    assert len(journal) == len(missed) * (4 + len(independent))
    for k in missed:
        start, stop = starts[base + k : base + k + 2]
        assert start < detached
        group = {
            r[3]: tuple(r[4:7])
            for r in journal
            if start <= r[0] < stop and r[2] == driver and r[7] == driver
        }
        # Status codes from the same private server build. The driver owes
        # exactly the worker and both dependent nodes. No pending peer work.
        assert set(group) == {driver, victim, downstream, witness} | independent
        assert group[driver][1] == 3
        assert group[victim] in ((1, 0, 1), (1, 0, 2))
        assert group[downstream] == group[witness] == (2, 1, 0)
        assert all(group[node][1:] == (0, 3) for node in independent)
    print(
        "driver incomplete cycles",
        len(missed),
        "fully attributed",
        len(missed),
        "late by duration",
        len(late),
    )
    # The first active cycle on the replacement output is a required
    # observation, even while silent. All other driver changes must coincide
    # with proven loss of the affected link.
    new_id = m["new"]["routes"][1]["links"][0]["token"]["id"]
    active = next(t for k, i, t in events if k == "A" and i == new_id and t > detached)
    present = set()
    foreign = 0
    for row in m["target-trace"]:
        if row[6] != driver:
            assert row[6] == downstream and detached < row[0] < active
            foreign += 1
        else:
            j = bisect_right(starts, row[0]) - 1 - base
            if j >= end:
                break
            assert j not in present
            present.add(j)
    absent = set(range(end)) - present
    assert all(
        j in missed
        or injection <= starts[base + j] < active
        and starts[base + j + 1] > detached
        for j in absent
    )
    assert all(starts[base + j] < active for j in absent)
    assert not set(missed) & present
    print(
        "target monitor silent callbacks on detached driver",
        foreign,
        "absent on original driver",
        len(absent),
    )
    print(
        "first new output active ms",
        (active - injection) / 1e6,
        "rearm request ms",
        (m["rearm"] - injection) / 1e6,
    )
    return active


def score_fault(folder):
    m = json.load(gzip.open(folder / "events.gz"))
    b = m["b"]
    n = 1024
    src = samples(folder, "source")
    trace = m["source-trace"]
    position = trace[b][2]
    driver = trace[b][6]
    starts = [int(t) for e, i, t in m["server"] if e == "S" and i == driver]
    base = bisect_right(starts, trace[b][0]) - 1
    done = [int(t) for e, i, t in m["server"] if e == "C" and i == driver]
    print(
        "driver",
        driver,
        "cycles",
        len(starts),
        "incomplete",
        sum(k == "I" for k, _, _ in m["server"]),
        "xruns",
        {k: v for k, v in m["xruns"].items() if v},
        "journal",
        len(m["edges"]),
    )
    print(
        "outstanding",
        Counter(tuple(row[3:7]) for row in m["edges"] if row[1] == 25 and row[5]),
    )
    assert 0 < len(m["edges"]) < 8192 and not m["source"][1] and base >= 0
    end = min(len(trace) - b, len(starts) - base - 1)
    assert end >= 25
    # The fault marker is keyed to ordinal 24. Do not search the recording.
    for j in range(2):
        h = ((24 * n + j) * 2654435761 + 2246822519) & 0xFFFFFFFF
        assert (
            src[((b + 24) * 3 + 1) * n + j]
            == (((h ^ (h >> 16)) & 65535) - 32768) / 1048576
        )
    bad = []
    for k in range(end):
        x = trace[b + k]
        a, z = starts[base + k : base + k + 2]
        j = bisect_right(done, a)
        if j >= len(done) or done[j] >= z or done[j] - a >= n * 1e9 / 48000:
            bad.append(k)
        assert (
            x[2] == position + k * n
            and x[6] == driver
            and x[3] == n
            and x[7:9] == [1, 48000]
            and a <= x[0] < x[0] + x[11] < min(z, a + n * 1e9 / 48000)
            and not x[10]
            and x[5] & 6 == 6
        )
    first_active = obligations(m, driver, starts, base, end, bad)
    if m["kind"] and "detected" in m:
        print("quarantine upper bound ms", (m["detected"] - starts[base + 25]) / 1e6)
    for lane, k in [(2, "healthy"), (1, "target")]:
        data = samples(folder, k)
        rows = m[k + "-trace"]
        counts = Counter()
        missing = []
        errors = 0
        runs = []
        for i, row in enumerate(rows):
            assert (
                row[3] == n and row[7:9] == [1, 48000] and row[4] == 1 and not row[10]
            )
            if row[6] != driver:
                assert (
                    lane == 1
                    and m["kind"]
                    and starts[base + 25]
                    <= row[0]
                    < (first_active if "live_studio" in m["before"] else m["rearm"])
                )
                assert not any(data[i * n : (i + 1) * n])
                continue
            j = bisect_right(starts, row[0]) - 1 - base
            assert row[2] == position + j * n
            if j >= end:
                break
            if j < 0:
                assert not any(data[i * n : (i + 1) * n])
                continue
            if j != sum(counts.values()):
                missing.append(j)
            assert (
                row[6] == driver
                and starts[base + j]
                <= row[0]
                < row[0] + row[11]
                < min(starts[base + j + 1], starts[base + j] + n * 1e9 / 48000)
                and row[11] * 48000 < n * 10**9
            )
            off = ((b + j - 1) * 3 + lane) * n
            want = src[off : off + n] if j else [0] * n
            received = data[i * n : (i + 1) * n]
            if lane == 1 and m["kind"] and j >= 25:
                if row[0] < m.get("rearm", float("inf")):
                    want = [0] * n
                elif "new" in m:
                    w = m["new"]["muted_workers"][0]["native"]
                    at = w["first"] + w["applied_at"]
                    want = [
                        x * max(0, min(1, (row[2] + t - at + 1) / 240))
                        for t, x in enumerate(want)
                    ]
            errors += sum(
                not abs(a - (0.5 if lane == 2 else -0.5) * x) <= 1e-5
                for a, x in zip(received, want, strict=True)
            )
            role = "audio" if any(received) else "silent"
            counts[role] += 1
            if not runs or runs[-1][1] != role:
                runs.append((j, role))
        print(
            k,
            "errors",
            errors,
            "blocks",
            sum(counts.values()),
            "of",
            end,
            "transitions",
            runs,
            "header",
            m[k],
        )
        if k == "healthy" or not m["kind"]:
            assert not missing and sum(counts.values()) == end
        if k == "healthy":
            assert not errors and not m[k][1]
            old = m["before"]["muted_workers"][1]
            new = m["status"]["muted_workers"][1]
            assert old["pid"] == new["pid"] and not new["native"]["late"]
        else:
            assert not errors and not m[k][1]
            if m["kind"]:
                assert runs[-1][1] == "audio" and end - runs[-1][0] >= 5
                assert all(0 <= j < end for j, _ in runs)
    assert "after" in m
    if m["kind"]:
        check_authority(m, starts[base + 25])


def check_authority(m, injection):
    victim, old = m["before"]["muted_workers"]
    for phase in ("incident", "detached", "replacement", "new", "after", "status"):
        new = m[phase]["muted_workers"][1]
        for field in (
            "pid",
            "generation",
            "binding",
            "applied_sequence",
            "requested_sequence",
            "render_permitted",
        ):
            assert old[field] == new[field], (phase, field)
        assert not new["fault"] and not new["native"]["late"]
        assert new["native"]["applied_at"] == old["native"]["applied_at"]
        for a, z in zip(m["before"]["routes"][2:], m[phase]["routes"][2:], strict=True):
            assert a["links"] == z["links"]
    assert 0 < m["detected"] - injection <= 2e9
    assert not any(
        new["native"]["progress"][key]
        for key in [
            "changes",
            "drops",
            "jumps",
            "wakes",
            "xruns",
            "discontinuities",
        ]
    )
    replacement = m["replacement"]["muted_workers"][0]
    assert not replacement["fault"]
    if "live_studio" not in m["replacement"]:
        assert replacement["safety_mute"]
    else:
        assert all(
            r["state"] == "satisfied" and r["links"][0]["state"] == "active"
            for r in m["replacement"]["routes"]
        )
    assert replacement["binding"]["node"] != victim["binding"]["node"]
    for phase in ("new", "after", "status"):
        restored = m[phase]["muted_workers"][0]
        assert restored["generation"] == replacement["generation"]
        assert restored["binding"] == replacement["binding"]
        assert (
            restored["render_permitted"]
            and not restored["fault"]
            and not restored["native"]["late"]
        )
        assert restored["applied_sequence"] == restored["requested_sequence"]
        for a, z in zip(m["replacement"]["routes"], m[phase]["routes"], strict=True):
            assert a["links"] == z["links"]
    assert m["new"]["muted_workers"][0]["pid"] != victim["pid"]
    if "live_studio" not in m["replacement"]:
        assert not m["replacement"]["muted_workers"][0]["render_permitted"]
    assert m["new"]["muted_workers"][0]["generation"] > victim["generation"]
    assert m["new"]["muted_workers"][0]["render_permitted"]
    for a, z in zip(m["before"]["routes"][:2], m["new"]["routes"][:2], strict=True):
        assert (
            a["links"][0]["serial"] != z["links"][0]["serial"]
            and z["links"][0]["owner"] == "service"
        )


if __name__ == "__main__":
    score_fault(out / sys.argv[1])
