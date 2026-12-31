"""Run after scripts/package-studio. Only the private M0 graph and synthetic audio."""

from contextlib import ExitStack
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import sys
import time

sys.path.insert(0, "tests/m3")
from c4 import Fixture, studio
from lab import Lab, REMOTE


class Repatch(Fixture):
    def __init__(
        self, stack, setup=None, *, runtime_info=False, vst3=None, display=None, kit="target/studio-kit"
    ):
        self.__dict__.update(vars(Lab(stack)))
        self.socket = self.root / REMOTE
        self.session = self.root / "studio.json"
        self.base = [
            str(Path(kit) / "shoal-engine"),
            "--remote",
            self.socket,
            "--session",
            "studio",
        ]
        self.env.update(
            XDG_DATA_HOME=self.root / "data",
            SHOAL_PLUGIN_CONFIG_HOME=self.root / "profile",
            SHOAL_D5_PRIVATE=f"{self.socket}:{self.server.pid}",
            SHOAL_SESSION_FILE=self.session,
        )
        if display:
            self.env.update(display)
        if runtime_info:
            self.env["SHOAL_RUNTIME_INFO"] = self.root / "runtime.json"
        if vst3:
            profile = self.root / "profile/shoal"
            profile.mkdir(parents=True, exist_ok=True)
            (profile / "vst3-folders.json").write_text(json.dumps([str(vst3)]))
            self.env["HOME"] = self.root
        doc = json.loads(Path("tests/m4/empty.json").read_text())
        rack = deepcopy(studio["racks"][0])
        rack["plan"]["outputs"][0]["mute"] = False
        doc.update(
            racks=[rack],
            nodes=[n for n in studio["nodes"] if n["key"] == rack["plan"]["id"]],
        )
        if setup:
            setup(doc, rack["plan"])
        self.session.write_text(json.dumps(doc))
        self.p = self.start(
            *self.base,
            "serve-live",
            str(self.server.pid),
            hashlib.sha256(self.session.read_bytes()).hexdigest(),
        )
        self.wait(lambda s: not s["studio"]["scanning"], timeout=15)
        self.edit("activate")
        s = self.wait(lambda s: s["muted_workers"][0]["state"] == "bound")
        self.pid = s["muted_workers"][0]["pid"]
        # Plugin logging must never share the PipeWire or control sockets.
        for fd in (1, 2):
            assert Path(f"/proc/{self.pid}/fd/{fd}").samefile("/dev/null"), fd
        self.rack = rack["plan"]["id"]

    def check(self, *, stop=True):
        probe = self.root / "probe"
        flags = self.run("pkg-config", "--cflags", "--libs", "libpipewire-0.3")
        self.run("cc", "tests/d5/probe.c", "-o", probe, *flags.split())
        for name, source in [("tone", "1"), ("receiver", "0"), ("keepalive", "0")]:
            self.start(
                probe, str(self.server.pid), source, "1024", "1", "1500", "0", name
            )

        def ports(direction):
            return self.run("pw-link", "-r", REMOTE, direction)

        self.wait(
            lambda _: "tone:lane-0" in ports("-o")
            and "receiver:lane-0" in ports("-i")
            and "keepalive:lane-0" in ports("-i")
        )

        def pin(direction):
            return next(
                line.strip()
                for line in ports(direction).splitlines()
                if self.rack in line
            )

        def link(edge, remove=False):
            self.run("pw-link", "-r", REMOTE, *(["-d"] if remove else []), *edge)

        def verify(signal=None):
            time.sleep(0.4)
            w = self.wait()["muted_workers"][0]
            assert w["state"] == "bound" and w["pid"] == self.pid, w["fault"]
            if signal is not None:
                peak = w["native"]["meters"]["outputs"][0]["peak"]
                assert peak > 0.001 if signal else peak == 0, peak

        link(("tone:lane-0", "keepalive:lane-0"))
        source = ("tone:lane-0", pin("-i"))
        sink = (pin("-o"), "receiver:lane-0")
        link(source)
        link(sink)
        verify(True)
        link(source, remove=True)
        verify(False)
        link(source)
        verify(True)
        link(sink, remove=True)
        verify()
        link(source, remove=True)
        verify()
        link(sink)
        link(source)
        verify(True)
        if stop:
            self.stop()
        print("PASS live rack repatching")


if __name__ == "__main__":
    with ExitStack() as stack:
        Repatch(stack).check()
