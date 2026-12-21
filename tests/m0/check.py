"""Run from repository root after cargo build --locked."""

import json
import os
import queue
import socket
import threading
from collections import Counter
from pathlib import Path
import select
import shutil
import subprocess as sp
import tempfile
import time
from contextlib import ExitStack

HERE = Path(__file__).resolve().parent
REMOTE = "shoal-m0"
CLI = (Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "debug" / "shoal").resolve()


def fixture(stack, *, audio=False, private_build=None, audit_cycles=False,
            initial_256=False, swap_sources=False):
    root = Path(
        stack.enter_context(tempfile.TemporaryDirectory(prefix="shoal-", dir="/tmp"))
    )
    for config in ["client.conf", "fixture.conf"]:
        shutil.copy(HERE / config, root)
    if audio:
        config = root / "fixture.conf"
        config.write_text(
            config.read_text().replace(
                "context.modules = [",
                "context.modules = [\n    { name = libpipewire-module-spa-node-factory }",
            )
        )
        with (root / "fixture.conf").open("a") as conf:
            conf.write("""
context.objects = [
    { factory = spa-node-factory args = {
        factory.name = support.node.driver
        node.name = Private-Driver
        priority.driver = 20000
    } }
]
""")
    if swap_sources:
        assert audio and audit_cycles
    if initial_256:
        assert audio
        config.write_text(config.read_text().replace(
            "context.properties = {", "context.properties = {\n    default.clock.quantum = 256"
        ))
    flags = sp.check_output(
        ["pkg-config", "--cflags", "--libs", "libpipewire-0.3"], text=True
    )
    sp.run(
        [
            "cc",
            "-Wall",
            "-Werror",
            *(["-DSHOAL_D5_AUDIT"] if audit_cycles else []),
            *(["-DSHOAL_SWAP_SOURCES"] if swap_sources else []),
            HERE / "server.c",
            *flags.split(),
            "-o",
            root / "server",
        ],
        check=True,
    )
    env = dict(
        TMPDIR=root,
        PATH="/usr/bin",
        HOME=root,
        XDG_RUNTIME_DIR=root,
        XDG_CONFIG_HOME=root,
        XDG_STATE_HOME=root,
        PIPEWIRE_RUNTIME_DIR=root,
        PIPEWIRE_CONFIG_DIR=root,
        PIPEWIRE_REMOTE=REMOTE,
        DBUS_SESSION_BUS_ADDRESS="unix:path=/dev/null",
    )

    if audio:
        env["SHOAL_AUDIO_TEST"] = "1"

    if private_build is not None:
        assert audio
        env.update(
            LD_LIBRARY_PATH=private_build / "src/pipewire",
            SPA_PLUGIN_DIR=private_build / "spa/plugins",
            PIPEWIRE_MODULE_DIR=private_build / "src/modules",
        )

    def start(*args, **kwargs):
        child_env = env
        if private_build is not None and Path(args[0]).name in (
            "server",
            "age-dsp",
            "age-c",
        ):
            child_env = dict(env, EDGE_LOG="1")
        proc = stack.enter_context(
            sp.Popen(args, env=child_env, stdin=sp.PIPE, stdout=sp.PIPE, **kwargs)
        )
        stack.callback(proc.kill)
        return proc

    def diagnostics(program, stderr):
        # Some unlinked null adapters lack optional SPA params. Never hide other errors.
        for line in stderr.splitlines():
            if (
                program == "pw-dump"
                and "res:-2" in line
                and (
                    "enum params id:15 (Spa:Enum:ParamId:Latency) failed" in line
                    or "enum params id:17 (Spa:Enum:ParamId:Tag) failed" in line
                )
            ):
                warnings["optional SPA params"] += 1
            else:
                raise AssertionError(line)

    def run(*args):
        result = sp.run(args, env=env, timeout=5, text=True, capture_output=True)
        diagnostics(args[0], result.stderr)
        result.check_returncode()
        return result.stdout

    return provision(root, env, start, run, diagnostics)


def provision(root, env, start, run, diagnostics):
    """Start (or restart) the compiled daemon in the same private runtime."""
    server = start(root / "server")
    for _ in range(100):
        if (root / REMOTE).is_socket():
            break
        time.sleep(0.01)
    if not (root / REMOTE).is_socket():
        raise RuntimeError("private socket missing")

    def dump():
        return json.loads(run("pw-dump", "-r", REMOTE, "-N"))

    core = next(x for x in dump() if x["type"].endswith(":Core"))
    if (
        core["info"]["name"] != REMOTE
        or core["info"]["props"]["application.process.id"] != server.pid
    ):
        raise RuntimeError("wrong fixture identity")

    def command(c):
        server.stdin.write(c.encode())
        server.stdin.flush()
        assert select.select([server.stdout], [], [], 3)[0]
        changes = []
        while True:
            line = server.stdout.readline()
            if line == b"ok\n":
                return changes
            op, global_id, interface = line.decode().split()
            changes.append((op, int(global_id), interface.split(":")[-1]))

    command("s")
    midi = start("pw-mididump", "-r", REMOTE)
    for _ in range(100):
        if midi.poll() is not None:
            raise RuntimeError("MIDI fixture failed")
        if "midi-dump:input" in run("pw-link", "-r", REMOTE, "-iI"):
            break
        time.sleep(0.01)
    else:
        raise RuntimeError("MIDI fixture did not register")
    return server, command, run, start, dump, root, env, diagnostics


warnings = Counter()
SINKS = [
    "games_sink",
    "music_sink",
    "desktop_sink",
    "chrome_sink",
    "discord_sink",
    "slack_sink",
]
SOURCES = ["mic_sink", "discord_mic_sink", "transcribe_sink"]
PAIRS = [
    (f"app{i}:monitor_{side}", f"{sink}:playback_{side}")
    for i, sink in enumerate(SINKS)
    for side in ["FL", "FR"]
] + [
    ("capture:capture_AUX0", "mic_sink:input_FL"),
    ("capture:capture_AUX1", "games_sink:playback_FL"),
    ("capture:capture_AUX2", "games_sink:playback_FR"),
    ("capture:capture_AUX0", "discord_mic_sink:input_FL"),
]
EXTRA = ("capture:capture_AUX0", "temporary:playback_FL")
KINDS = {"Device", "Node", "Port", "Link"}


def kind(obj):
    return obj["type"].split(":")[-1]


def normalize(data):
    records = []
    for obj in data:
        t = kind(obj)
        if t not in KINDS:
            continue
        info = obj["info"]
        p = info["props"]

        def number(key):
            return int(p[key]) if key in p else None

        def flag(key):
            if key in p:
                return {"true": True, "false": False, "0": False, "1": True}[
                    str(p[key]).lower()
                ]

        perms = sum(
            dict(r=0o400, w=0o200, x=0o100, m=0o10, l=0o20)[i]
            for i in obj["permissions"]
        )
        row = dict(
            type=t, id=obj["id"], serial=number("object.serial"), permissions=perms
        )
        if t in ("Node", "Device"):
            row.update(
                name=p.get(t.lower() + ".name"),
                description=p.get(t.lower() + ".description"),
                **{"class": p.get("media.class")},
            )
        if t == "Node":
            row.update(device=number("device.id"))
        if t in ("Node", "Link"):
            row.update(state=info["state"], error=info.get("error"))
        if t == "Link":
            for end in ["output", "input"]:
                for part in ["node", "port"]:
                    row[end + "_" + part] = info[f"{end}-{part}-id"]
        if t == "Port":
            fmt = p.get("format.dsp")
            media = {"32 bit float mono audio": "audio", "8 bit raw midi": "midi"}.get(
                fmt
            )
            row.update(
                direction=info["direction"],
                node=number("node.id"),
                local_id=number("port.id"),
                format=fmt,
                media=media,
                name=p.get("port.name"),
                channel=p.get("audio.channel"),
                monitor=flag("port.monitor"),
                physical=flag("port.physical"),
            )
        records.append(row)
    return sorted(records, key=lambda r: r["id"])


def manifest(rows, step):
    nodes = {r["name"]: r for r in rows if r["type"] == "Node"}
    devices = [r for r in rows if r["type"] == "Device"]
    assert len(devices) == 1 and devices[0]["name"] == "m0-device"
    assert nodes["capture"]["device"] == devices[0]["id"]
    for name in SINKS + [
        "master_sink",
        "recorder_sink",
        "null_sink",
        "master_gain_input",
    ]:
        assert nodes[name]["class"] == "Audio/Sink"
    for name in SOURCES:
        assert nodes[name]["class"] == "Audio/Source/Virtual"
    assert nodes["master_gain_output"]["class"] == "Audio/Source"
    assert all(nodes[f"app{i}"]["class"] == "Stream/Output/Audio" for i in range(6))
    assert (
        nodes["games_sink"]["description"]
        == nodes["music_sink"]["description"]
        == "Test endpoint"
    )
    assert ("temporary" in nodes) == (step in (1, 2, 3, 4))
    if "temporary" in nodes:
        assert nodes["temporary"]["description"] == (
            "Changed in place" if step >= 3 else "Test endpoint"
        )
    node_names = {r["id"]: n for n, r in nodes.items()}
    ports = {
        node_names[r["node"]] + ":" + r["name"]: r for r in rows if r["type"] == "Port"
    }
    assert ports["midi-dump:input"]["media"] == "midi"
    for n in (
        SINKS
        + ["master_sink", "recorder_sink", "null_sink", "master_gain_input"]
        + SOURCES
    ):
        prefixes = ("input", "capture") if n in SOURCES else ("playback", "monitor")
        for prefix, direction in zip(prefixes, ["input", "output"]):
            for side in ["FL", "FR"]:
                p = ports[f"{n}:{prefix}_{side}"]
                assert (p["direction"], p["channel"]) == (direction, side)
    for i in range(3):
        assert ports[f"capture:capture_AUX{i}"]["channel"] == f"AUX{i}"
    expected = PAIRS + ([EXTRA] if step in (2, 3) else [])
    assert len({a for a, b in PAIRS}) == 15
    assert Counter((ports[a]["id"], ports[b]["id"]) for a, b in expected) == Counter(
        (r["output_port"], r["input_port"]) for r in rows if r["type"] == "Link"
    )
    assert Counter(r["type"] for r in rows) == dict(
        Device=1,
        Node=22 + int("temporary" in nodes),
        Port=87 + 4 * int("temporary" in nodes),
        Link=len(expected),
    )


def check_links(rows, listings):
    for direction, text in zip(["output", "input"], listings[:2]):
        assert Counter(int(line.split()[0]) for line in text.splitlines()) == Counter(
            r["id"] for r in rows if r.get("direction") == direction
        )
    links = {}
    for line in listings[2].splitlines():
        fields = line.split()
        if fields[1] in ("|->", "|<-"):
            ends = (current, int(fields[2]))
            if fields[1] == "|<-":
                ends = ends[::-1]
            assert links.setdefault(int(fields[0]), ends) == ends
        else:
            current = int(fields[0])
    assert links == {
        r["id"]: (r["output_port"], r["input_port"])
        for r in rows
        if r["type"] == "Link"
    }


def frame(line, sequence):
    data = json.loads(line)
    assert data["schema"] == data["generation"] == 1 and data["complete"] is True
    assert data["sequence"] == sequence
    rows = data["objects"]
    assert [r["id"] for r in rows] == sorted({r["id"] for r in rows})
    return rows


def compare(actual, expected):
    if actual != expected:
        diff = [r for r in actual if r not in expected], [
            r for r in expected if r not in actual
        ]
        raise AssertionError(f"unexpected {diff[0][:2]}, missing {diff[1][:2]}")


class Watch:
    def __init__(self, process):
        self.frames = queue.Queue()
        self.sequence = 0
        self.process = process

        def read():
            for line in process.stdout:
                self.frames.put((time.monotonic(), line))

        self.thread = threading.Thread(target=read, daemon=True)
        self.thread.start()

    def expect(self, expected, confirmed, limit=2):
        deadline = confirmed + limit
        while True:
            try:
                timestamp, line = self.frames.get(
                    timeout=max(0, deadline - time.monotonic())
                )
            except queue.Empty:
                if self.sequence:
                    compare(self.latest, expected)
                raise AssertionError("watch missed deadline")
            self.latest = frame(line, self.sequence)
            self.sequence += 1
            assert timestamp <= deadline
            if self.latest == expected:
                # The observer can see the event before pw-link exits.
                return round((timestamp - confirmed) * 1000, 3)


def failure_cases(cli, root, env, server, start, initial):
    def fails(path, expected):
        begin = time.monotonic()
        result = sp.run(
            [CLI, "--remote", path], env=env, capture_output=True, timeout=5
        )
        elapsed = time.monotonic() - begin
        assert (
            result.returncode == 1 and not result.stdout and expected in result.stderr
        ), result
        assert elapsed < 5
        print(
            "B5",
            path.name,
            round(elapsed * 1000, 3),
            "ms",
            result.stderr.decode().strip().split(": ", 2)[-1],
        )

    fails(root / "absent", b"absent")
    with socket.socket(socket.AF_UNIX) as silent:
        silent.bind(str(root / "silent"))
        silent.listen()
        fails(root / "silent", b"timeout waiting for registry sync")

    begin = time.monotonic()
    proc = start(*cli, "--watch", "15", stderr=sp.PIPE)
    watch = Watch(proc)
    watch.expect(initial, begin, 5)
    begin = time.monotonic()
    server.kill()
    assert proc.wait(timeout=5) == 1
    watch.thread.join(1)
    error = proc.stderr.read()
    assert watch.frames.empty() and b"PipeWire error" in error, error
    print(
        "B5 terminated server",
        round((time.monotonic() - begin) * 1000, 3),
        "ms",
        error.decode().strip(),
    )


class Monitor:
    """Independent info and metadata events, in addition to server lifecycle hooks."""

    def __init__(self, start, stack, root, initial):
        self.errors = stack.enter_context((root / "monitor.log").open("w+"))
        self.process = start(
            "stdbuf", "-oL", "pw-dump", "-r", REMOTE, "-Nm", stderr=self.errors
        )
        self.batches = queue.Queue()

        def read():
            batch = []
            for line in self.process.stdout:
                batch.append(line)
                if line.rstrip() == b"]":
                    self.batches.put(json.loads(b"".join(batch)))
                    batch = []

        self.thread = threading.Thread(target=read, daemon=True)
        self.thread.start()
        first = self.batches.get(timeout=3)
        compare(normalize(first), initial)
        assert any(kind(x) == "Metadata" for x in first)

    def finish(self, allowed, diagnostics):
        assert self.process.poll() is None
        self.process.terminate()
        self.thread.join(2)
        assert not self.thread.is_alive()
        self.errors.seek(0)
        diagnostics("pw-dump", self.errors.read())
        counts = Counter()
        while not self.batches.empty():
            for event in self.batches.get():
                if "type" not in event:  # removals audited synchronously on the server
                    assert event["info"] is None
                    continue
                t = kind(event)
                if t == "Client":
                    continue
                assert t in KINDS, event
                row = normalize([event])[0]
                assert row in allowed, row
                counts[t] += 1
        assert counts["Node"] >= 10 and counts["Link"] >= 5, counts
        print("B6 independent info events", counts)


def main(stack):
    server, command, run, start, dump, root, env, diagnostics = fixture(stack)

    def link(*args):
        run("pw-link", "-r", REMOTE, *args)

    for pair in PAIRS:
        link(*pair)
    cli = [CLI, "--remote", root / REMOTE]

    def config():
        return {p.name: p.read_bytes() for p in root.glob("*.conf")}

    def metadata():
        return [x for x in dump() if kind(x) == "Metadata"]

    baseline = config(), metadata()
    assert baseline[1], "no server metadata available for comparison"
    initial = normalize(dump())
    monitor = Monitor(start, stack, root, initial)
    allowed = initial.copy()
    command("a")
    audit = Counter()

    def check_events(expected=()):
        observed = []
        for op, oid, t in command("a"):
            audit[op + t] += 1
            if t != "Client":
                observed.append((op, oid, t))
        assert sorted(observed) == sorted(expected), (observed, expected)

    manifest(initial, 0)
    print("fixture", Counter(r["type"] for r in initial))
    timings = []

    def checkpoint(step, watch=None, confirmed=None):
        for attempt in range(3):
            before = normalize(dump())
            if not watch:
                begin = time.monotonic()
                observed = frame(run(*cli), 0)
                elapsed = time.monotonic() - begin
                assert elapsed < 5
            lists = [
                run("pw-link", "-r", REMOTE, option) for option in ["-oI", "-iI", "-lI"]
            ]
            after = normalize(dump())
            if before != after:
                print("unstable reference interval", step, attempt + 1)
                continue
            manifest(before, step)
            check_links(before, lists)
            if watch:
                return watch.expect(before, confirmed)
            compare(observed, before)
            return round(elapsed * 1000, 3)
        raise AssertionError("inconclusive after three unstable intervals")

    for _ in range(10):
        timings.append(checkpoint(0))
    print("B1/B2 one-shot ms", timings, flush=True)
    check_events()
    begin = time.monotonic()
    watch = Watch(start(*cli, "--watch", "5"))
    print("watch initial ms", watch.expect(initial, begin, 5))
    check_events()
    previous = {(r["id"], r["type"]) for r in initial}
    for cycle in range(5):
        times = []
        for step, action in enumerate(
            [
                lambda: command("+"),
                lambda: link(*EXTRA),
                lambda: command("="),
                lambda: link("-d", *EXTRA),
                lambda: command("-"),
            ],
            1,
        ):
            action()
            times.append(checkpoint(step, watch, time.monotonic()))
            allowed.extend(r for r in watch.latest if r not in allowed)
            current = {(r["id"], r["type"]) for r in watch.latest}
            check_events(
                [("+", *x) for x in current - previous]
                + [("-", *x) for x in previous - current]
            )
            previous = current
        print("B3 cycle", cycle + 1, "ms", times, flush=True)
    compare(normalize(dump()), initial)
    assert watch.process.wait(timeout=6) == 0
    watch.thread.join(1)
    assert watch.frames.empty()
    assert baseline == (config(), metadata())
    check_events()
    assert audit["+Client"] == audit["-Client"]
    monitor.finish(allowed, diagnostics)
    print(
        "B6 audit",
        audit,
        "frames",
        watch.sequence,
        "pw-dump warnings",
        warnings,
        flush=True,
    )
    failure_cases(cli, root, env, server, start, initial)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions required")
    with ExitStack() as stack:
        main(stack)
