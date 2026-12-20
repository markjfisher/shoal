"""Trace the muted coordinator across the same private C4 policy handoff."""

import sys, select, time
from contextlib import ExitStack

sys.path.insert(0, "tests/m3")
import c4

with ExitStack() as stack:
    f = c4.Fixture(stack)
    f.env["SHOAL_TRACE_FEED"] = "1"
    c4.policy(f)
    if sys.argv[1:] in (["hold"], ["loss"], ["overflow"]):
        case = sys.argv[1]
        trace = f.root / "coordinator.log"
        old_start = f.start
        log = stack.enter_context(trace.open("wb"))
        f.start = lambda *args, **kw: (
            old_start(*args, stderr=log, **kw)
            if args[0] == f.base[0]
            else old_start(*args, **kw)
        )
        # Same record-left route and replacement as the C4 cycles case.
        f.configure([c4.studio["routes"][1]])
        f.service()
        f.edit("activate")
        s = f.settled(1)
        f.server.terminate()
        f.server.wait(3)
        f.socket.unlink(missing_ok=True)
        f.env["SHOAL_REVERSE"] = "1"
        f.server, f.cmd, f.run, f.start, f.dump, _, f.env, f.diag = c4.m0["provision"](
            f.root, f.env, f.start, f.run, f.diag
        )
        current = f.wait(lambda s: s["generation"] > 1 and len(s["links"]) == 1)
        assert f.audit() == [("+", "Link")]
        assert not any(w["pid"] for w in current["muted_workers"])
        hold = f.socket.with_suffix(".hold")
        hold.touch()
        assert (
            select.select([f.p.stdout], [], [], 3)[0]
            and f.p.stdout.readline() == b"coordinator held\n"
        )

        def published(action, match):
            offset = trace.stat().st_size
            start = time.monotonic()
            action()
            while match not in trace.read_bytes()[offset:]:
                assert time.monotonic() - start < 2

        if case == "loss":
            published(
                lambda: f.link("-d", current["links"][0]["token"]["id"]),
                b"links=Some([])",
            )
        elif case == "overflow":
            for _ in range(6):
                published(lambda: f.cmd("t"), b"Live replaced=")
        c4.policy(f)
        hold.unlink()
        f.p.stdin.write(b"r")
        f.p.stdin.flush()
        s = f.wait(
            lambda s: f.route(s)["state"] in ("paused", "satisfied")
            and s["observation"] > current["observation"]
        )
        events = f.wp_events + f.audit()
        print(trace.read_text(), f.route(s)["reason"], events)
        f.check(s)
        if case == "hold":
            assert f.route(s)["state"] == "satisfied" and events == [
                ("-", "Link"),
                ("+", "Link"),
            ]
            assert "witness 2." in trace.read_text()
        else:
            assert (
                f.route(s)["state"] == "paused"
                and "observation gap" in f.route(s)["reason"]
            )
            assert events == [("-", "Link")] and not f.links()
            assert s["submissions"] == current["submissions"]
        f.stop()
    else:
        c4.cycles(f)
