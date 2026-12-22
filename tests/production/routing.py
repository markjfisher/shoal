"""Same application, one approved declared destination, retained external policy."""

import sys, os, json

assert __debug__ and os.environ["SHOAL_INSTALLED_TEST"]
sys.path.insert(0, "tests/owner")
from streams import Preview, ExitStack, by

with ExitStack() as stack:
    f = Preview(stack)
    d = f.doc
    d["schema"] = 6
    d["nodes"].append(
        dict(
            key="player",
            position=None,
            selector={
                "application": dict(
                    id="process:7:browser:Browser",
                    stream="Playback",
                    **{"class": "Stream/Output/Audio"}
                )
            },
        )
    )
    for ch in ("FL", "FR"):
        d["routes"].append(
            dict(
                key="player-" + ch,
                paused=None,
                output=dict(
                    node="player", port="monitor_" + ch, channel=ch, media="audio"
                ),
                input=dict(
                    node="desktop_sink",
                    port="playback_" + ch,
                    channel=ch,
                    media="audio",
                ),
                include_target={
                    "virtual": {"name": "null_sink", "class": "Audio/Sink"}
                },
            )
        )
    f.session.write_text(json.dumps(d))

    def files():
        return [
            (file.read_bytes(), file.stat().st_mtime_ns) if file.exists() else None
            for file in (f.session, f.session.with_suffix(".previous.json"))
        ]

    f.session.with_suffix(".running").write_text(d["uuid"])
    before = files()
    f.launch()
    f.edit("activate")

    def wait(n):
        return f.wait(
            lambda s: len(s["links"]) == n
            and all(r["state"] == "satisfied" for r in s["routes"][:39]),
            timeout=10,
        )

    wait(41)
    base = f.links()
    for i in range(10):
        if i == 5:

            def silent():
                return next(
                    k
                    for k, v in by(f.dump(), "Node").items()
                    if v["props"]["node.name"] == "null_sink"
                )

            old = silent()
            f.cmd("U")
            assert silent() != old
        f.cmd("N" if i % 2 == 0 else "K")
        for ch in ("FL", "FR"):
            f.link("browser:monitor_" + ch, "null_sink:playback_" + ch)
        s = wait(45)
        assert all(
            r["state"] == "satisfied" and len(r["links"]) == 1 for r in s["routes"][39:]
        )
        g = f.dump()
        nodes, links, ports = (by(g, k) for k in ("Node", "Link", "Port"))
        assert sorted(
            (
                nodes[l["input-node-id"]]["props"]["node.name"],
                ports[l["input-port-id"]]["props"]["port.name"],
            )
            for l in links.values()
            if nodes[l["output-node-id"]]["props"]["node.name"] == "browser"
        ) == [
            (k, "playback_" + ch)
            for k in ("desktop_sink", "null_sink")
            for ch in ("FL", "FR")
        ]
        f.cmd("C")
        wait(41)
        assert f.links() == base
        assert files() == before, "automatic routing rewrote the session or backup"
    print(
        "PASS 10 targeted recreations, exactly one external Null and managed Desktop stereo pair each"
    )
    f.cmd("J")
    for ch in ("FL", "FR"):
        f.link("browser:monitor_" + ch, "discord_sink:playback_" + ch)
    f.cmd("b")
    assert all(len(r["links"]) == 1 for r in wait(45)["routes"][39:])
    f.cmd("P")
    assert all(r["state"] == "waiting" for r in wait(43)["routes"][39:])
    f.cmd("C")
    wait(41)
    f.cmd("K")
    for ch in ("FL", "FR"):
        f.link("browser:monitor_" + ch, "null_sink:playback_" + ch)
    wait(45)
    for ch in ("FL", "FR"):
        f.edit("narrow", "player-" + ch)
        wait(44 if ch == "FL" else 43)
    assert all(r["state"] == "waiting" for r in wait(43)["routes"][39:])
    assert sum(not l["owned"] for l in wait(43)["links"]) == 4
    f.cmd("C")
    wait(41)
    f.shutdown()
    print("PASS default + explicit different target")
