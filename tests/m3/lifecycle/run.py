"""Bounded live experiment. Private M0 only. Decode saved planes independently."""

import json, struct, sys, time
from pathlib import Path
from collections import Counter

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from lab import Lab, ExitStack, ask, by
from decode import reference

MODES = ("active", "inactive", "passive", "anchor")


def wait_for(check):
    deadline = time.monotonic() + 1
    while time.monotonic() < deadline:
        if check():
            return
    raise AssertionError("required observation missing")


def capture(folder, mode):
    folder.mkdir()
    doc = dict(mode=mode, phases=[], generations=[])
    with ExitStack() as stack:
        f = Lab(stack, 256)
        f.host = Path("target/m3b/lifecycle").resolve()
        clients = {}

        def spawn(i, ni, no, passive=False, inactive=False):
            for key, flag in [("SHOAL_PASSIVE", passive), ("SHOAL_INACTIVE", inactive)]:
                if flag:
                    f.env[key] = "1"
                else:
                    f.env.pop(key, None)
            clients[i] = f.spawn((i, ni, no))

        def save(i, filename):
            ask(clients[i], "z")
            (folder / filename).write_bytes((f.root / f"life-{i}").read_bytes())

        def status(i):
            return ask(clients[i], "r")[0]

        def blocks(i, count):
            wait_for(lambda: status(i)[1] >= count)

        def snapshot(name):
            rows = f.dump()
            mapping = {v[0]: k for k, v in f.nodes.items()}
            links = {
                f'{mapping[v["output-node-id"]]}>{mapping[v["input-node-id"]]}': [
                    v["state"],
                    bool(v["props"].get("link.passive")),
                    v.get("format", {}).get("format") if v.get("format") else None,
                    v["props"]["object.serial"],
                ]
                for v in by(rows, "Link").values()
            }
            entry = dict(
                name=name,
                links=links,
                rack=status(2),
                primary=status(1)[1],
                extra=status(6)[1],
            )
            doc["phases"].append(entry)
            return entry

        def stage(i, outlets):
            # Only mutually passive endpoints. Link negotiation must be
            # observed before the active input can trigger processing.
            p = clients[i]
            assert ask(p, "a") == [0]

            def ready():
                r = status(i)
                return all(r[3 + j] and r[6 + j] for j in range(outlets))

            wait_for(ready)
            return status(i)

        def activate(generation):
            pre = mode in ("passive", "anchor", "fresh")
            spawn(2, 1, 2, pre, mode != "active")
            doc["generations"].append(f.nodes[2][:2])
            if not pre:
                f.link(0, 2)
            if mode in ("anchor", "fresh"):
                base = 9 if generation and mode == "fresh" else 7
                f.link(2, base)
                f.link(2, base + 1, 1)
            else:
                f.link(2, 1)
            if generation and mode not in ("anchor", "fresh"):
                f.link(2, 6, 1)
            if mode != "active":
                before = snapshot("inactive")
                assert before["rack"] == [2, 0, 0, 0, 0, 0, 0, 0]
                assert all(
                    v[0] == "init" and v[2] is None
                    for k, v in before["links"].items()
                    if "2" in k
                )
                if pre:
                    stage(2, 2 if generation or mode in ("anchor", "fresh") else 1)
                    staged = snapshot("staged")
                    if (
                        staged["rack"][1]
                        or staged["rack"][0] != 2
                        or not all(
                            v[:3] == ["paused", True, "F32P"]
                            for k, v in staged["links"].items()
                            if k.startswith("2>")
                        )
                    ):
                        doc["refused"] = "recovery" if generation else "initial"
                        return False
                    f.link(0, 2)
                else:
                    assert ask(clients[2], "a") == [0]
            if mode in ("anchor", "fresh"):
                blocks(2, 1)
                f.link(2, 1)
                if generation:
                    f.link(2, 6, 1)
            return True

        # The driver is running before either target lifecycle begins.
        spawn(0, 0, 1)
        spawn(3, 1, 0)
        spawn(4, 1, 1, True, True)
        spawn(5, 1, 0, True)
        spawn(1, 1, 0, mode == "passive")
        spawn(6, 1, 0, mode == "passive")
        if mode in ("anchor", "fresh"):
            spawn(7, 1, 0, True)
            spawn(8, 1, 0, True)
        f.link(0, 3)
        f.link(4, 5)
        assert stage(4, 1)[:2] == [2, 0]
        f.link(0, 4)
        blocks(5, 4)
        stable = f.links()

        def finish():
            doc["xruns"] = {k: v for k, v in f.xruns().items() if v}
            for i in (1, 6, 7, 8, 9, 10, 5, 3, 4, 2, 0):
                if i in clients:
                    save(i, str(i))
            (folder / "result.json").write_text(json.dumps(doc))
            for p in list(f.groups):
                f.close(p)

        if not activate(0):
            return finish()
        blocks(1, 16)
        old = snapshot("before-hot")
        assert old["extra"] == 0
        f.link(2, 6, 1)
        blocks(6, 24)
        hot = snapshot("after-hot")
        assert old["links"]["2>1"] == hot["links"]["2>1"]
        assert all(v[0] == "active" for v in hot["links"].values())
        save(2, "first")
        # Explicit removal and replacement. No automatic retry or bypass.
        victim = clients.pop(2)
        victim.kill()
        assert victim.wait(2) == -9
        f.groups.pop(victim)
        oid = f.nodes.pop(2)[0]
        wait_for(lambda: oid not in by(f.dump(), "Node"))
        assert f.links() == stable
        doc["idle"] = [status(i)[1] for i in (1, 6)]
        if mode == "fresh":
            spawn(9, 1, 0, True)
            spawn(10, 1, 0, True)
        bases = {i: ask(clients[i], "v")[0] for i in (1, 6)}
        if not activate(1):
            return finish()
        assert doc["generations"][0][1] != doc["generations"][1][1]
        # Unlinked receivers still get callbacks. Require actual input
        # buffers after replacement, independent of whether they are correct.
        for i, base in bases.items():
            wait_for(lambda: ask(clients[i], "v")[0] >= base + 32)
        active = snapshot("recovered")
        assert all(v[0] == "active" for v in active["links"].values())
        assert stable.items() <= f.links().items()
        rows = f.dump()
        for oid, _, pins in f.nodes.values():
            node = by(rows, "Node")[oid]
            assert not node["params"]["ProcessLatency"] and not node["props"].get(
                "node.async"
            )
            for pid, _ in pins.values():
                lat = by(rows, "Port")[pid]["params"]["Latency"]
                assert lat and all(
                    not value
                    for entry in lat
                    for k, value in entry.items()
                    if k != "direction"
                )
        assert not any(v["props"].get("link.async") for v in by(rows, "Link").values())
        finish()


FRAME = struct.Struct("=8Q768f")
PLANE = struct.Struct("=256f")


def wet(at, first):
    level = 0.0
    values = []
    for i, x in enumerate(reference(0, at, False)):
        level = level + 1 / 240 if at == first and i < 239 else 1.0
        values.append(-0.5 * x * level)
    return PLANE.unpack(PLANE.pack(*values))


def decode(folder):
    doc = json.loads((folder / "result.json").read_text())
    data = {
        p.name: list(FRAME.iter_unpack(p.read_bytes()))
        for p in folder.iterdir()
        if not p.suffix
    }
    problems = Counter()
    checked = Counter()
    missing = Counter()
    driver = data["0"][0][2]
    racknames = ["first", "2"] if "first" in data else ["2"]
    starts = {name: data[name][0][0] for name in racknames + ["4"] if data[name]}

    def match(label, actual, expected, previous=None):
        checked[label] += 256
        if actual != expected:
            problems[label + (".previous" if actual == previous else ".bad")] += sum(
                a != b for a, b in zip(actual, expected)
            )

    for name, rows in data.items():
        control = name in ("0", "3", "4", "5")
        if not rows and not doc.get("refused"):
            problems[name + ".empty"] += 1
        last = None
        for row in rows:
            at, tick, d, n, rate, mask, sent, fault = row[:8]
            if (d, n, rate, fault) != (driver, 256, 48000, 0):
                problems[name + ".clock_or_fault"] += 1
            if last is not None and at != last + 256:
                problems[name + ".gap"] += 1
            last = at
            x = row[8:264]
            raw = reference(0, at, False)
            if name == "0":
                if sent != 1:
                    problems["0.missing"] += 1
                match("0.source", row[264:520], raw)
            elif name == "3":
                if not mask:
                    problems["3.missing"] += 1
                match("3.direct", x, raw)
            elif name in ("first", "2", "4"):
                if not mask:
                    problems[name + ".no_input"] += 1
                match(name + ".input", x, raw, reference(0, at - 256, False))
                if name == "4" and not sent:
                    problems["4.missing"] += 1
                for j in range(2):
                    if sent & (1 << j):
                        match(
                            name + ".out" + str(j),
                            row[264 + 256 * j : 520 + 256 * j],
                            wet(at, starts[name]),
                        )
            else:
                if not mask:
                    missing[name] += 1
                    if control:
                        problems[name + ".missing"] += 1
                    continue
                rack = (
                    "4"
                    if control
                    else ("2" if "2" in starts and at >= starts["2"] else "first")
                )
                if rack not in starts:
                    problems[name + ".no_producer"] += 1
                    continue
                label = name + "." + rack
                match(label, x, wet(at, starts[rack]), wet(at - 256, starts[rack]))
                if x == raw:
                    problems[name + ".dry"] += 1
    # A disconnected victim may run with no input while its worker is gone.
    # Never exempt a delivered sample, or a missing active-route block.
    if "first" in data:
        for name in ("1", "6", "7", "8", "9", "10"):
            if name not in data:
                continue
            for row in data[name]:
                at = row[0]
                if row[5]:
                    continue
                if (
                    doc["mode"] == "fresh"
                    and name in ("7", "8")
                    and at > data["first"][-1][0]
                ):
                    # These receivers belong only to the first worker.
                    continue
                if (
                    doc["mode"] == "fresh"
                    and name in ("1", "6")
                    and at > data["first"][-1][0]
                ):
                    # During recovery these receivers are linked *after*
                    # the private listeners. Check from first delivery.
                    if not any(
                        r[5] and starts.get("2", at + 1) <= r[0] < at
                        for r in data[name]
                    ):
                        continue
                if at <= data["first"][-1][0] or (
                    "2" in starts
                    and at >= starts["2"]
                    and any(
                        r[0] == at and r[6] & (2 if name in ("6", "8", "10") else 1)
                        for r in data["2"]
                    )
                ):
                    problems[name + ".missing_live"] += 1
        if not doc.get("refused"):
            for label in ("1.first", "6.first", "1.2", "6.2"):
                if checked[label] < 16 * 256:
                    problems[label + ".short"] += 1
    if doc["xruns"]:
        problems["xruns"] += sum(doc["xruns"].values())
    return dict(
        case=folder.name,
        mode=doc["mode"],
        refused=doc.get("refused"),
        checked=checked,
        missing=missing,
        errors=problems,
    )


if __name__ == "__main__":
    root = Path(sys.argv[1])
    if len(sys.argv) == 2:
        cases = sorted(root.iterdir())
    else:
        rounds = int(sys.argv[2])
        assert 1 <= rounds <= 16
        root.mkdir(parents=True)
        cases = [
            root / f"{j:02d}-{m}"
            for j in range(rounds)
            for m in (
                ("fresh",)
                if sys.argv[3:] == ["fresh"]
                else (MODES if j < 2 else MODES[:2])
            )
        ]
    failed = False
    for case in cases:
        if len(sys.argv) > 2:
            capture(case, case.name.split("-")[1])
        result = decode(case)
        print(json.dumps(result), flush=True)
        failed |= bool(result["errors"] or result["refused"])
        if len(sys.argv) > 2 and any(
            k.startswith(("0.", "3.", "4.", "5.")) for k in result["errors"]
        ):
            raise SystemExit("unrelated route disruption")
    sys.exit(int(failed))
