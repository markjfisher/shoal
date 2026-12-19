"""Last B gate. A failed independent path stops the experiment immediately."""

from lab import Lab, ExitStack, ask, clean, by
import json, select, time, signal


def heartbeat(p, active, replies=None):
    """Bound control response and require callback progress only while active."""
    last = None
    for _ in range(2):
        p.stdin.write(b"b\n")
        p.stdin.flush()
        if not select.select([p.stdout], [], [], 0.25)[0]:
            return False
        reply = p.stdout.readline()
        if not reply:
            return False
        beat = json.loads(reply)[0][1]
        if replies is not None:
            replies.append(beat)
        if last is not None:
            return not active or beat != last
        last = beat
        time.sleep(0.15)


def trial(f, kind, busy, trial_id):
    target = f.spawn((5, 1, 1))
    oid = f.nodes[5][0]
    if busy:
        f.link(3, 5)
        f.link(5, 4)
    time.sleep(0.25)
    rows = by(f.dump(), "Node")
    driver = rows[f.nodes[2][0]]["props"]["node.driver-id"]
    assert (rows[oid]["state"] == "running") == busy
    assert not busy or rows[oid]["props"]["node.driver-id"] == driver
    assert heartbeat(target, busy)
    skipped = [] if busy else [p for p, s in f.groups.items() if s[0][0] in (3, 4, 5)]
    label = f'{kind}-{f.n}-{trial_id}-{"busy" if busy else "idle"}'
    # Each trial has a matched healthy interval. Idle interval exceeds the
    # failure threshold and explicitly verifies absence of callbacks.
    beats = ask(target, "b")
    reference = f.measure(
        "clean-" + label, 0.85 if busy else 2.1, {1: [101], 4: [101]}, skip=skipped
    )
    clean(reference, 48000, f.n)
    if not busy:
        assert beats == ask(target, "b") and heartbeat(target, False)
    unrelated = {f.nodes[i][0] for i in (0, 1, 2)}
    links = f.links()
    keep = {k: v for k, v in links.items() if oid not in v[1:]}
    assert len(keep) == 2
    f.cmd("a")
    incident = dict(
        trial=label, quantum=f.n, driver=driver, victim=oid, victim_pid=target.pid
    )

    def interrupt():
        time.sleep(0.2)
        start = time.monotonic()
        if kind == "stall":
            target.send_signal(signal.SIGSTOP)
            assert not heartbeat(target, busy)
            incident["detected_ms"] = round(1000 * (time.monotonic() - start), 3)
        if kind == "callback":
            # The control pipe must keep answering. A pipe timeout cannot
            # accidentally satisfy this test of stalled render progress.
            ask(target, "i6")
            while not ask(target, "h", 0.25)[0][0]:
                assert time.monotonic() - start < 0.5
                time.sleep(0.002)
            replies = []
            assert not heartbeat(target, True, replies)
            assert len(replies) == 2 and replies[0] == replies[1]
            assert ask(target, "h", 0.25) == [[1, replies[0]]]
            incident.update(
                callback_beats=replies,
                detected_ms=round(1000 * (time.monotonic() - start), 3),
            )
        target.kill()
        assert target.wait(3) == -signal.SIGKILL
        incident["reaped_ms"] = round(1000 * (time.monotonic() - start), 3)
        while oid in by(f.dump(), "Node"):
            assert time.monotonic() - start < 5
            time.sleep(0.01)
        incident["removed_ms"] = round(1000 * (time.monotonic() - start), 3)

    result = f.measure(
        label,
        0.85 if busy else 2.1,
        {1: [101], 4: [301]},
        interrupt,
        skip=set(skipped + [target]),
        masks={3: (0, 0), 4: (0, 0)},
    )
    after = f.links()
    events = [e for e in f.cmd("a") if e[2] in ("Node", "Port", "Link")]
    incident.update(remaining=after, expected=keep, events=events)
    print(json.dumps(incident), flush=True)
    survivor = [v for v in result["nodes"] if v["id"] in (0, 1, 2)]
    survivor_xruns = {k: v for k, v in result["xruns"].items() if k in unrelated}
    # Stop before any further trial if the independent rack suffers.
    assert len(survivor) == 3 and after == keep
    clean(
        dict(result, nodes=survivor, xruns=survivor_xruns, link_changes=0),
        48000,
        f.n,
        0.85 if busy else 2.1,
    )
    assert all(node["driver"] == driver for node in survivor)
    assert not any(v["bad"] for v in result["nodes"])
    assert (
        incident.get("detected_ms", 0) < 2000
        and max(incident["removed_ms"], incident["reaped_ms"]) < 5000
    )
    assert not any(op == "+" for op, _, _ in events)
    assert {k for _, k, t in events if t == "Link"} == links.keys() - keep.keys()
    assert not result["xruns"].get(driver), "shared driver xrun requires review"
    f.close(target)


def run(n, callback=False):
    with ExitStack() as stack:
        f = Lab(stack, n)
        for spec in [(0, 0, 1), (1, 1, 0), (2, 1, 1), (3, 0, 1), (4, 1, 0)]:
            f.spawn(spec)
        f.link(0, 2)
        f.link(2, 1)
        for kind in (("callback",) if callback else ("kill", "stall")):
            for i in range(5):
                trial(f, kind, callback or i != 0, i)
        for p in list(f.groups):
            f.close(p)


if __name__ == "__main__":
    import argparse

    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--callback", action="store_true", help="stall only the rendering callback"
    )
    args = parser.parse_args()
    run(1024, args.callback)
    run(256, args.callback)
