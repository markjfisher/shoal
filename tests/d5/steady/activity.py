"""GUI lifetime and sample-indexed edit exercises for qualified native paths."""

from pathlib import Path
import json, time, signal, math
from live import worker
from lab import by


def churn(stack, f, m, folder):
    from d2 import Editor, it, qa

    screen = qa.display(stack)
    it.CLI = Path("target/d5/steady/shoal").resolve()
    it.OUT = folder
    rows = f.dump()
    saved = f.session.read_bytes()
    events = m["gui"] = []

    def attach():
        start = time.monotonic()
        d = Editor(
            lambda *a: f.start(*a, "--session", "studio", "--attach"),
            screen,
            f.env,
            f.socket,
            expected=[len(by(rows, k)) for k in ("Node", "Port", "Link")],
        )
        d.wait(lambda v: v.get("racks"))
        delta = time.monotonic() - start
        assert delta <= 5 and not d.view["patching"]
        events.append([d.proc.pid, delta])
        return d

    for i in range(6):
        d = attach()
        if i == 0:
            d.shot("attached")
        if i % 2:
            d.proc.kill()
            assert d.proc.wait(3) == -signal.SIGKILL
        else:
            d.close()
    d = attach()
    d.shot("reconnected")
    d.close()
    assert f.session.read_bytes() == saved


def edits(stack, f, m, folder):
    plan = f.plan

    def commit(key, value, **kwargs):
        addr = dict(rack=f.id, processor=plan["outputs"][0]["port"]["id"], key=key)
        return f.edit(
            "rack-commit", json.dumps(dict(address=addr, values=[value])), **kwargs
        )

    def status(s):
        w = worker(s, f.id)
        assert w["pid"] == m["pids"]["r0"] and not w["fault"]
        return w["native"]

    seq = status(f.wait(lambda s: status(s)["meters"] and status(s)["applied"]))[
        "applied"
    ]
    baseline = json.loads(f.session.read_bytes())["revision"]
    watcher = f.start(*f.base, "watch", "--json")
    assert json.loads(watcher.stdout.readline())["version"] == 1
    paused = time.monotonic()
    old = f.call("rack-preview")["expect"]
    edits = m["edits"] = []
    requests = [
        ("trim", -6),
        ("bypass", True),
        ("mute", True),
        ("mute", False),
        ("bypass", False),
        ("trim", 0),
    ]
    requests += [("trim", -3 if i % 2 == 0 else 0) for i in range(94)]
    for i, (key, val) in enumerate(requests):
        start = time.monotonic()
        commit(key, val)
        if not i:
            commit("trim", -8, expect=old, allow=(3,))
        state = f.wait(lambda s: status(s)["applied"] > seq)
        current = status(state)
        assert current["applied"] == seq + 1
        seq += 1
        edits.append(
            [
                key,
                val,
                seq,
                current["applied_at"],
                current["meters"],
                time.monotonic() - start,
            ]
        )
    # Leave the consumer unread for at least 30 seconds while the editor commits.
    time.sleep(max(0, 30 - (time.monotonic() - paused)))
    watcher.kill()
    watcher.wait(2)
    m["stalled"] = time.monotonic() - paused
    begin = time.monotonic()
    state = f.wait(
        lambda s: status(s)["meters"] and status(s)["samples"] > current["samples"]
    )
    m["reconnect"] = time.monotonic() - begin
    m["limits"] = state["limits"]
    m["fresh"] = status(state)
    assert m["reconnect"] < 1 and m["limits"]["queue_peak"] <= m["limits"]["queue"]
    assert (
        len(edits) == 100
        and json.loads(f.session.read_bytes())["revision"] == baseline + 100
    )


def verify(m, root, s):
    from array import array

    n = m["quantum"]
    offset = m["starts"]["r0"][0]
    k = m["end"] - offset
    source = array("f")
    with (root / "generator").open("rb") as stream:
        stream.seek(32 + offset * n * 4)
        source.fromfile(stream, k * n)
    expected = array("f")
    g = -0.5
    dry = False
    mute = False
    trim = 1
    prev = 0
    for key, value, _, at, _, _ in m["edits"] + [("end", 0, 0, len(source), None, 0)]:
        assert prev < at <= len(source) and at % n == 0
        expected.extend(x * g for x in source[prev:at])
        if key == "end":
            break
        if key == "bypass":
            dry = value
        if key == "mute":
            mute = value
        if key == "trim":
            trim = 10 ** (value / 20)
        target = 0 if mute else 1 if dry else -0.5 * trim
        expected.extend(
            source[at + i] * (g + (target - g) * (i + 1) / 240) for i in range(240)
        )
        g = target
        prev = at + 240
    for i in range(240):
        expected[i] *= (i + 1) / 240
    for name in ["line", "mirror"]:
        delta = (m["starts"][name][0] - offset) * n
        actual = array("f")
        with (root / name).open("rb") as stream:
            stream.seek(32)
            actual.fromfile(stream, len(expected) - delta)
        s.pcm(name, actual, expected[delta:], 1e-5)
    meter = []
    for _, _, _, _, frame, _ in m["edits"]:
        if not frame:
            continue
        end = frame["window"] * 4800
        for signal, key in ((source, "inputs"), (expected, "outputs")):
            chunk = signal[end - 4800 : end]
            assert len(chunk) == 4800
            level = frame[key][0]
            meter.extend(
                [
                    abs(max(map(abs, chunk)) - level["peak"]),
                    abs(
                        math.sqrt(math.fsum(x * x for x in chunk) / 4800) - level["rms"]
                    ),
                ]
            )
    m["meter_errors"] = [len(meter), max(meter)]
    s.check(max(meter) <= 1e-5, "meter")


def voice(n):
    from identity import signal
    from array import array

    speech = array("f", Path("target/d5/input.f32").read_bytes())
    return signal(0x4050 + n, 0, 336000, speech)


def mixed(m, root, s):
    from array import array
    from live import reference

    n = m["quantum"]
    src = voice(n)[: m["end"] * n]
    start = m["starts"].get("r0", [0])[0] * n
    if m["mode"] == "service":
        wet = reference(src[start:].tobytes(), n)
        gain = 0.75
    else:
        wet = src[start:]
        gain = -0.5
    for i in range(len(wet)):
        wet[i] *= gain * min(1, (i + 1) / 240)
    s.check(max(map(abs, wet)) > 0.01, "inactive")
    for key in m["probes"]:
        effect = key in ("line", "mirror") and m["mode"] != "direct"
        j = m["starts"][key][0] * n
        expected = wet[j - start :] if effect else src[j:]
        actual = array("f")
        with (root / key).open("rb") as file:
            file.seek(32)
            actual.fromfile(file, len(expected))
        s.pcm(key, actual, expected, 1e-5 if effect else 0)


def asymmetric(m, root, s):
    from array import array

    n = m["quantum"]
    end = m["end"]
    ins = m["starts"]["r0"]
    generator = array("f")
    with (root / "generator").open("rb") as file:
        file.seek(32)
        generator.fromfile(file, end * n * 3)
    for key in ["line", "mirror"]:
        start = m["starts"][key]
        count = len(start)
        expected = array("f")
        actual = array("f")

        def sample(c, b, i):
            return generator[(b * 3 + c) * n + i] if b >= ins[c] else 0

        with (root / key).open("rb") as file:
            file.seek(32)
            for b in range(min(start), end):
                for c in range(count):
                    if b < start[c]:
                        file.seek(n * 4, 1)
                        continue
                    actual.fromfile(file, n)
                    for i in range(n):
                        v = -0.5 * sample(c, b, i)
                        if not c:
                            v += 0.25 * sample(2, b, i)
                        expected.append(v * min(1, ((b - min(ins)) * n + i + 1) / 240))
        s.pcm(key, actual, expected, 1e-5)
