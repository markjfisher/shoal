"""Isolated native Wayland acceptance. Run after building with gui-qa."""

import os
import json
import signal
import queue
import threading
import socket
import runpy
import subprocess as sp
import time
from pathlib import Path
from contextlib import ExitStack
import tempfile

m0 = runpy.run_path("tests/m0/check.py")


def display(stack):
    root = Path(
        stack.enter_context(tempfile.TemporaryDirectory(prefix="shoal-display-"))
    )
    config = root / "sway.conf"
    config.write_text(
        "swaybg_command -\nxwayland disable\noutput * mode 1920x1080\ndefault_border none\nseat * hide_cursor 0\n"
    )
    env = dict(
        HOME=root,
        PATH="/usr/bin",
        XDG_RUNTIME_DIR=root,
        WLR_BACKENDS="headless",
        WLR_LIBINPUT_NO_DEVICES="1",
        WLR_RENDERER="pixman",
        LIBGL_ALWAYS_SOFTWARE="1",
    )
    sway = stack.enter_context(
        sp.Popen(["sway", "--unsupported-gpu", "-c", config], env=env)
    )
    stack.callback(sway.terminate)
    for _ in range(100):
        sockets = [s for s in root.glob("wayland-*") if s.is_socket()]
        ipc = list(root.glob("sway-ipc*sock"))
        if sockets and ipc:
            env.update(WAYLAND_DISPLAY=str(sockets[0]), SWAYSOCK=str(ipc[0]))
            return env
        time.sleep(0.02)
    raise RuntimeError("headless sway failed")


def server(stack):
    proc, cmd, run, start, dump, root, env, diag = m0["fixture"](stack)
    for pair in m0["PAIRS"]:
        run("pw-link", "-r", m0["REMOTE"], *pair)
    return proc, cmd, run, start, dump, root, env, diag


REMOTE = m0["REMOTE"]
NORMAL = m0["normalize"]
OUT = Path("target/m1")
OUT.mkdir(exist_ok=True)


class Window:
    def __init__(self, start, env, screen, path):
        self.screen = screen
        env.update(
            WAYLAND_DISPLAY=screen["WAYLAND_DISPLAY"],
            LIBGL_ALWAYS_SOFTWARE="1",
            SHOAL_QA="1",
        )
        self.queue = queue.Queue()
        self.begin = time.monotonic()
        self.process = start(m0["CLI"], "--remote", path, "--gui")

        def read():
            for line in self.process.stdout:
                self.queue.put((time.monotonic(), line.strip()))

        self.reader = threading.Thread(target=read, daemon=True)
        self.reader.start()
        self.last = None

    def expect(self, phase, rows=None, limit=5, since=None, generation=1, first=False):
        since = since or self.begin
        deadline = since + limit
        while True:
            try:
                stamp, data = self.queue.get(
                    timeout=max(0, deadline - time.monotonic())
                )
            except queue.Empty:
                raise AssertionError(
                    (phase, self.process.poll(), self.last and self.last["phase"])
                )
            assert stamp <= deadline
            if data in [b"paused", b"resumed"]:
                assert data.decode() == phase
                return stamp
            frame = json.loads(data)
            if self.last and self.last["generation"] == frame["generation"]:
                assert frame["revision"] >= self.last["revision"]
            self.last = frame
            assert sorted(frame["drawn"]) == sorted(
                [
                    r["id"],
                    r["output_node"],
                    r["output_port"],
                    r["input_node"],
                    r["input_port"],
                ]
                for r in frame["items"]
                if r["type"] == "Link"
            )
            if frame["generation"] != generation:
                continue
            status = frame["phase"]
            if (next(iter(status)) if isinstance(status, dict) else status) != phase:
                assert not first, status
                continue
            if (
                rows is not None
                and sorted(frame["items"], key=lambda r: r["id"]) != rows
            ):
                assert not first, "stale first view"
                continue
            return round((stamp - since) * 1000, 3)

    def key(self, key):
        # Use the isolated compositor exclusively, never the user's seat.
        assert self.screen["WAYLAND_DISPLAY"].startswith(
            str(self.screen["XDG_RUNTIME_DIR"]) + "/"
        )
        sp.run(
            ["wtype", "-s", "120", "-k", key, "-s", "120"], env=self.screen, check=True
        )

    def capture(self, name):
        time.sleep(0.18)
        sp.run(["grim", OUT / (name + ".png")], env=self.screen, check=True)
        print(name, self.last["generation"], self.last["revision"], flush=True)

    def close(self):
        self.process.terminate()
        self.process.wait(3)
        self.reader.join(2)


def verify(run, dump, step):
    for attempt in range(3):
        before = NORMAL(dump())
        listings = [run("pw-link", "-r", REMOTE, opt) for opt in ("-oI", "-iI", "-lI")]
        if NORMAL(dump()) == before:
            m0["check_links"](before, listings)
            if step is not None:
                m0["manifest"](before, step)
            return before
        print("rejected unstable interval", attempt)
    raise AssertionError("unstable fixture")


def pause(window, proc, cmd, dump, kill):
    revision = window.last["revision"]
    window.key("p")
    t = window.expect("paused", since=time.monotonic())
    for _ in range(105):
        cmd("t")
        time.sleep(0.009)
    expected = NORMAL(dump())
    number = 210 if kill else 105
    assert any(r.get("description") == f"Update {number}" for r in expected)
    if kill:
        time.sleep(0.12)
        proc.kill()
        proc.wait(2)
    assert time.monotonic() - t < 2
    end = window.expect("resumed", since=t)
    assert end - t >= 2
    elapsed = window.expect(
        "Disconnected" if kill else "Live", expected, 2, end, first=True
    )
    delta = window.last["revision"] - revision
    assert delta > 2
    print(
        "paused seconds",
        round(end - t, 4),
        "worker revision delta",
        delta,
        "resume ms",
        elapsed,
        "loss",
        kill,
    )


def main(stack):
    screen = display(stack)
    proc, cmd, run, start, dump, root, env, diag = server(stack)
    path = root / REMOTE
    initial = verify(run, dump, 0)
    configs = {f: f.read_bytes() for f in root.glob("*.conf")}
    metadata = [r for r in dump() if m0["kind"](r) == "Metadata"]
    monitor = m0["Monitor"](start, stack, root, initial)
    cmd("a")

    def audit(expected=()):
        events = [e for e in cmd("a") if e[2] != "Client"]
        assert sorted(events) == sorted(expected), events

    times = []
    for i in range(10):
        before = NORMAL(dump())
        window = Window(start, env, screen, path)
        times.append(window.expect("Live", before))
        assert initial == before == verify(run, dump, 0)
        if i < 9:
            window.close()
        audit()
    print("cold ms", times)
    window.capture("overview")
    # The private headless seat has no physical pointer.
    window.key("h")
    time.sleep(0.7)
    window.capture("detail")
    assert (OUT / "detail.png").read_bytes() != (OUT / "overview.png").read_bytes()
    window.key("j")
    allowed = initial.copy()
    previous = initial
    for cycle in range(5):
        times = []
        for step, action in enumerate(
            [
                lambda: cmd("+"),
                lambda: run("pw-link", "-r", REMOTE, *m0["EXTRA"]),
                lambda: cmd("="),
                lambda: run("pw-link", "-r", REMOTE, "-d", *m0["EXTRA"]),
                lambda: cmd("-"),
            ],
            1,
        ):
            last = window.last["revision"]
            action()
            confirmed = time.monotonic()
            current = verify(run, dump, step)
            ms = window.expect("Live", current, 2, confirmed)
            assert window.last["revision"] > last
            times.append((window.last["revision"], ms))
            if cycle == 0 and step == 2:
                window.capture("arrival")
            new = {(r["id"], r["type"]) for r in current}
            old = {(r["id"], r["type"]) for r in previous}
            audit([("+", *e) for e in new - old] + [("-", *e) for e in old - new])
            allowed.extend(r for r in current if r not in allowed)
            previous = current
        print("watch revision/ms", times)
    assert previous == initial
    assert [r for r in dump() if m0["kind"](r) == "Metadata"] == metadata
    assert all(f.read_bytes() == content for f, content in configs.items())
    monitor.finish(allowed, diag)
    audit()
    cmd("?")
    print("incomplete ms", window.expect("Incomplete", initial, since=time.monotonic()))
    window.capture("incomplete")
    cmd("!")
    window.expect("Live", initial, since=time.monotonic())
    cmd("h")
    hw = verify(run, dump, None)
    assert sum(r.get("physical") is True for r in hw) == 3
    assert sum(r["type"] == "Device" for r in hw) == 2
    idle = next(d["id"] for d in hw if d.get("name") == "m1-idle")
    assert not any(r.get("device") == idle for r in hw)
    window.expect("Live", hw, since=time.monotonic())
    window.capture("hardware")
    assert [t for _, _, t in cmd("a") if t != "Client"] == ["Device"]
    pause(window, proc, cmd, dump, False)
    audit()
    pause(window, proc, cmd, dump, True)
    window.capture("disconnected")
    for gen in range(2, 5):
        path.unlink(missing_ok=True)
        proc, cmd, run, start, dump, root, env, diag = m0["provision"](
            root, env, start, run, diag
        )
        for pair in m0["PAIRS"]:
            run("pw-link", "-r", REMOTE, *pair)
        expected = verify(run, dump, 0)
        cmd("a")
        t = time.monotonic()
        window.key("r")
        print("reconnect", gen, "ms", window.expect("Live", expected, 5, t, gen))
        assert verify(run, dump, 0) == expected
        audit()
        if gen == 4:
            sp.run(
                ["swaymsg", "output HEADLESS-1 mode 3840x2160"], env=screen, check=True
            )
            window.capture("large")
            proc.send_signal(signal.SIGSTOP)
            print(
                "silent established connection ms",
                window.expect("Disconnected", expected, 5, time.monotonic(), gen),
            )
            proc.kill()
        else:
            proc.kill()
            print(
                "disconnect ms",
                window.expect("Disconnected", expected, 5, time.monotonic(), gen),
            )
        proc.wait(2)
    window.close()
    missing = Window(start, env, screen, root / "absent")
    print("missing socket ms", missing.expect("Disconnected", []))
    missing.close()
    with socket.socket(socket.AF_UNIX) as silent:
        silent.bind(str(root / "silent"))
        silent.listen()
        stalled = Window(start, env, screen, root / "silent")
        print("syncing ms", stalled.expect("Synchronizing", []))
        print("silent socket ms", stalled.expect("Disconnected", []))
        stalled.close()
    print("PASS", m0["warnings"])


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions required")
    with ExitStack() as stack:
        main(stack)
