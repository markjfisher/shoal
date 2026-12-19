"""Run with a new output directory. No Shoal dependencies."""

import json, time, sys, tempfile, subprocess as sp
from contextlib import ExitStack
from pathlib import Path


def run(out):
    out.mkdir()
    with ExitStack() as stack:
        tmp = Path(stack.enter_context(tempfile.TemporaryDirectory(dir="/tmp")))
        remote = "edge-private"
        env = dict(
            PATH="/usr/bin",
            HOME=tmp,
            XDG_RUNTIME_DIR=tmp,
            PIPEWIRE_RUNTIME_DIR=tmp,
            PIPEWIRE_REMOTE=remote,
            PIPEWIRE_CONFIG_DIR=tmp,
            XDG_CONFIG_HOME=tmp,
            DBUS_SESSION_BUS_ADDRESS="unix:path=/dev/null",
        )
        (tmp / "client.conf").write_text(
            """context.properties = { support.dbus = false }
context.spa-libs = { support.* = support/libspa-support }
context.modules = [
 { name = libpipewire-module-protocol-native }
 { name = libpipewire-module-metadata }
 { name = libpipewire-module-client-node }
]
"""
        )
        (tmp / "edge.conf").write_text("""context.properties = {
 core.daemon = true
 core.name = edge-private
 default.clock.rate = 48000
 default.clock.quantum = 256
 support.dbus = false
}
context.spa-libs = {
 audio.convert.* = audioconvert/libspa-audioconvert
 support.* = support/libspa-support
}
context.modules = [
 { name = libpipewire-module-protocol-native }
 { name = libpipewire-module-metadata }
 { name = libpipewire-module-access }
 { name = libpipewire-module-client-node }
 { name = libpipewire-module-spa-node-factory }
 { name = libpipewire-module-link-factory }
]
context.objects = [
 { factory = spa-node-factory args = {
    factory.name = support.node.driver
    node.name = Private-Driver
    priority.driver = 20000
 } }
]
""")

        if serial:
            env["EDGE_SERIAL"] = "1"

        def start(*args, stdout=None):
            p = stack.enter_context(sp.Popen(args, env=env, stdout=stdout))
            stack.callback(p.kill)
            return p

        def cli(*args):
            return sp.check_output(args, env=env, timeout=3)

        daemon = start("pipewire", "-c", "edge.conf")
        for _ in range(100):
            if (tmp / remote).is_socket():
                break
            time.sleep(0.01)
        assert (tmp / remote).is_socket() and daemon.poll() is None

        def dump():
            return json.loads(cli("pw-dump", "-r", remote))

        core = next(r for r in dump() if r["type"].endswith(":Core"))
        if (
            core["info"]["name"] != remote
            or core["info"]["props"]["application.process.id"] != daemon.pid
        ):
            raise RuntimeError("wrong private daemon")
        names = ("source", "gain", "sink") + (("direct",) if warm else ())
        branches = [("gain", "sink")]
        for j in range(1, fan):
            pair = (f"gain{j}", f"sink{j}")
            branches.append(pair)
            names += pair
        if serial:
            names += tuple("pre" + gain for gain, _ in branches)
        order = list(names)
        if reverse:
            order.sort(key=lambda name: name.startswith("gain"))
        for name in order:
            start(binary, name, stdout=stack.enter_context((out / name).open("wb")))
            if reverse:
                for _ in range(100):
                    if any(
                        v["type"].endswith(":Node")
                        and v["info"]["props"].get("node.name") == name
                        for v in dump()
                    ):
                        break
                    time.sleep(0.002)
                else:
                    raise RuntimeError("missing node")
        for _ in range(100):
            ports = [v for v in dump() if v["type"].endswith(":Port")]
            if len(ports) >= 1 + (3 + 2 * serial) * fan + warm:
                break
            time.sleep(0.01)
        if warm:
            cli("pw-link", "-r", remote, "source:out", "direct:in")
            time.sleep(int(out.name) % 16 / 3000)
        pending = []
        for gain, sink in branches:
            if overlap:
                pending.append(
                    start("pw-link", "-r", remote, "source:out", gain + ":in")
                )
                time.sleep(int(out.name) % 8 / 10000)
                pending.append(
                    start("pw-link", "-r", remote, gain + ":out", sink + ":in")
                )
                continue
            if serial:
                cli("pw-link", "-r", remote, "source:out", "pre" + gain + ":in")
                cli("pw-link", "-r", remote, "pre" + gain + ":out", gain + ":in")
            else:
                cli("pw-link", "-r", remote, "source:out", gain + ":in")
            # Sweep link request phase across one 256-frame period.
            if not warm:
                time.sleep(int(out.name) % 16 / 3000)
            cli("pw-link", "-r", remote, gain + ":out", sink + ":in")
        for p in pending:
            assert p.wait(3) == 0
        time.sleep(0.08)
        graph = dump()
        links = [v["info"] for v in graph if v["type"].endswith(":Link")]
        assert len(links) == (2 + serial) * fan + warm and all(
            v["state"] == "active" and not v["props"].get("link.async") for v in links
        )
        for v in graph:
            if v["type"].endswith(":Port"):
                params = v["info"]["params"]["Latency"]
                assert params and all(
                    not val
                    for row in params
                    for key, val in row.items()
                    if key != "direction"
                )
        for _ in range(200):
            if all((out / n).stat().st_size for n in names):
                break
            time.sleep(0.01)
        data = [(out / n).read_text().splitlines() for n in names]
        assert all(len(rows) == 128 for rows in data)
        return [
            (sum(int(l.split()[3]) for l in rows), sum(int(l.split()[4]) for l in rows))
            for rows in data
        ]


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("enable Python assertions")
    root = Path(sys.argv[1]).resolve()
    root.mkdir()
    binary = root / "edge"
    flags = sp.check_output(
        ["pkg-config", "--cflags", "--libs", "libpipewire-0.3"], text=True
    ).split()
    sp.run(
        [
            "cc",
            "-O2",
            "-Wall",
            "-Werror",
            Path(__file__).with_name("edge.c"),
            *flags,
            "-o",
            binary,
        ],
        check=True,
    )
    serial = "--serial" in sys.argv
    overlap = "--overlap" in sys.argv
    assert not (serial and overlap)
    reverse = "--sinks-first" in sys.argv
    fan = 4 if "--fan" in sys.argv else 1
    warm = "--warm" in sys.argv or fan > 1
    failed = False
    assert 0 < int(sys.argv[2]) <= 64
    for i in range(int(sys.argv[2])):
        r = run(root / str(i))
        print(i, r, flush=True)
        failed |= any(bad for bad, _ in r)
    sys.exit(int(failed))
