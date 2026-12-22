"""Owner service rehearsal on M0 only. No desktop fallback."""

from contextlib import ExitStack
import sys, json, hashlib, subprocess as sp, time, os
from pathlib import Path

sys.path.insert(0, "tests/m3")
from lab import Lab, REMOTE, by
from c4 import Fixture
from studio import out, home, sides, buses


class Preview(Fixture):
    def __init__(self, stack, private_build=None):
        lab = Lab(stack, 1024, audit_cycles=True, private_build=private_build)
        self.__dict__.update(vars(lab))
        self.lab = lab
        self.socket = self.root / REMOTE
        self.env.update(
            XDG_DATA_HOME=self.root / "data",
            SHOAL_PLUGIN_CONFIG_HOME=self.root / "profile",
            LADSPA_PATH=f"{home}/audio/plugins/ladspa:/usr/lib/ladspa",
            LV2_PATH=self.root,
        )
        self.policy = self.root / "shoal/handover.json"
        self.policy.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        self.policy.write_text(json.dumps(dict(block_nodes=[], block_processes=[])))
        self.session = self.root / "data/shoal/sessions/studio.json"
        self.base = [
            (out / "release" if (out / "release").exists() else out) / "shoal",
            "--remote",
            self.socket,
            "--session",
            "studio",
        ]
        self.run(self.base[0], "--import", out / "fixture.json", "studio")
        self.doc = json.loads(self.session.read_text())
        # An independent external unity connection stands in for the filter.
        for side in sides:
            self.link(
                "master_gain_input:monitor_" + side,
                "master_gain_output:playback_" + side,
            )
        self.original = self.links()

    def launch(self, negative=False, missing=False):
        if os.environ.get("SHOAL_INSTALLED_TEST"):
            self.env["SHOAL_D5_PRIVATE"] = f"{self.socket}:{self.server.pid}"
            self.p = self.start(
                *self.base,
                "serve-live",
                str(self.server.pid),
                hashlib.sha256(self.session.read_bytes()).hexdigest(),
            )
            del self.env["SHOAL_D5_PRIVATE"]
            s = self.wait(lambda s: not s["studio"]["scanning"], timeout=24)
            assert "live_studio" in s and (missing or not s["studio"]["faults"])
            return
        sha = hashlib.sha256(self.session.read_bytes()).hexdigest()
        args = [*self.base, "serve-owner", str(self.server.pid)]
        if negative:
            for extra, digest in [
                ({}, sha),
                ({"SHOAL_D5_PRIVATE": f"{self.socket}:{self.server.pid}"}, "0" * 64),
            ]:
                r = sp.run(
                    args + [digest],
                    env=self.env | extra,
                    capture_output=True,
                    timeout=5,
                )
                assert r.returncode and self.links() == self.original
                print("refused", r.stdout.decode().strip(), r.stderr.decode()[:120])
        self.env["SHOAL_D5_PRIVATE"] = f"{self.socket}:{self.server.pid}"
        self.p = self.start(*args, sha)
        del self.env["SHOAL_D5_PRIVATE"]
        s = self.wait(lambda s: not s["studio"]["scanning"], timeout=20)
        assert not s["owner_preview"]["armed"] and (
            missing or not s["studio"]["faults"]
        ), s["studio"]["faults"]
        assert not s["private_diagnostic"]
        print("supervisor", self.p.pid, self.base[0], flush=True)
        print("loaded", sha, len(s["routes"]))

    def stage(self):
        if os.environ.get("SHOAL_INSTALLED_TEST"):
            self.edit("activate")
            return self.wait(
                lambda s: all(
                    r["state"] == "satisfied" and r["links"][0]["state"] == "active"
                    for r in s["routes"]
                )
                and all(w["render_permitted"] for w in s["muted_workers"]),
                timeout=10,
            )
        self.edit("owner-arm", allow=(2,))
        self.edit("activate")
        s = self.wait(
            lambda s: all(
                r["state"] == "satisfied" and r["links"][0]["state"] == "active"
                for r in s["routes"]
            ),
            timeout=8,
        )
        assert all(
            w["safety_mute"] and not w["render_permitted"] for w in s["muted_workers"]
        )
        print(
            "staged",
            len(s["links"]),
            [(w["name"], w["state"]) for w in s["muted_workers"]],
        )
        self.edit("rack-map", "{}", allow=(2,))
        self.edit("owner-arm", allow=(3,), expect="stale")
        return s

    def shutdown(self):
        self.edit(
            "stop",
            "--release",
            expect=self.call("rack-preview", allow=(0, 1, 4))["expect"],
        )
        assert self.p.wait(3) == 0
        assert self.links() == self.original
        print("Released managed links, baseline intact")


if __name__ == "__main__":
    with ExitStack() as stack:
        f = Preview(stack)
        f.launch(True)
        f.stage()
        f.shutdown()
