"""Explicit disposable private server only. Score every delivered frame."""

import sys, json, os, time, struct, math, shutil, tempfile
from array import array
from contextlib import ExitStack
from pathlib import Path
from prepare import out, bundle, reference

sys.path.insert(0, "tests/m3")
from c4 import Fixture, worker
from lab import Lab, REMOTE


class Live(Fixture):
    def __init__(
        self,
        stack,
        n,
        voice,
        *,
        audit_cycles=False,
        private_build=None,
        initial_256=False,
        document=None,
        test_plugins=None,
    ):
        lab = Lab(
            stack,
            n,
            audit_cycles=audit_cycles,
            private_build=private_build,
            initial_256=initial_256,
        )
        self.__dict__.update(vars(lab))
        self.lab = lab
        if test_plugins is not None:
            self.env["LADSPA_PATH"] = test_plugins
        if initial_256:
            self.env["SHOAL_QA_INITIAL_256"] = "1"
        self.socket = self.root / REMOTE
        self.session = self.root / "data/shoal/sessions/studio.json"
        self.env.update(
            XDG_DATA_HOME=self.root / "data",
            SHOAL_PLUGIN_CONFIG_HOME=self.root / "profile",
            LV2_PATH=bundle.parent,
        )
        self.base = [
            (out / "shoal").absolute(),
            "--remote",
            self.socket,
            "--session",
            "studio",
        ]
        doc = (
            document
            if document is not None
            else json.loads((out / "voice.json").read_text())
        )
        if document is None and not voice:
            doc["chains"] = []
            doc["racks"][0]["name"] = "Line"
            doc["racks"][0]["plan"]["outputs"][0]["sends"][0]["coefficient"] = -0.5
        self.plan = doc["racks"][0]["plan"]
        self.id = self.plan["id"]
        path = self.root / "studio.json"
        path.write_text(json.dumps(doc))
        self.run(self.base[0], "--import", path, "studio")
        self.env["SHOAL_D5_PRIVATE"] = f"{self.socket}:{self.server.pid}"
        self.p = self.start(*self.base, "serve-studio", str(self.server.pid), "--edit")
        state = self.wait(lambda s: not s["studio"]["scanning"], timeout=20)
        assert state["private_diagnostic"]
        assert not state["studio"]["faults"], state["studio"]["faults"]
        self.edit("activate")

        def armed(s):
            w = worker(s, self.id)
            assert not w["fault"], w
            return w["state"] == "bound" and w.get("native")

        self.status = self.wait(armed, timeout=5)
        self.name = next(
            o["info"]["props"]["node.name"]
            for o in self.dump()
            if o["type"].endswith(":Node")
            and self.id in o["info"]["props"]["node.name"]
        )
        self.xruns = lab.xruns
        self.voice = voice

    def probe(self, key, source=False, seconds=12):
        p = self.start(
            out / "probe",
            str(self.server.pid),
            str(int(source)),
            str(self.n),
            "1",
            str(int(seconds * 48000 / self.n)),
            str(int(self.voice)),
            key,
        )
        for _ in range(100):
            if any(
                o["type"].endswith(":Node") and o["info"]["props"]["node.name"] == key
                for o in self.dump()
            ):
                return p
            assert p.poll() is None
        raise AssertionError(key)

    def pin(self, d):
        return self.name + ":port-" + self.plan[d][0]["port"]["id"].replace("-", "")

    def capture(self, key):
        path = self.root / key
        with path.open("rb") as f:
            k, bad, start, end, peak = struct.unpack("=IIQQQ", f.read(32))
            assert k > 0 and not bad, (key, k, bad, start, end)
            data = array("f", f.read(k * self.n * 4))
        print(key, start, k, peak)
        return start, data

    def live(self, *, fanout=None):
        if fanout is None:
            fanout = self.voice
        self.probe("generator", True)
        receivers = ["line"] if not fanout else ["voice", "mic", "discord"]
        for name in receivers:
            self.probe(name)
        before = self.xruns()
        self.link("generator:lane-0", self.pin("inputs"))
        self.link(self.pin("outputs"), receivers[0] + ":lane-0")
        if fanout:
            ports = self.run("pw-link", "-r", REMOTE, "-i").splitlines()
            for sink, rx in [("mic_sink", "mic"), ("discord_mic_sink", "discord")]:
                port = next(
                    p for p in ports if p.startswith(sink + ":") and p.endswith("FL")
                )
                self.link(self.pin("outputs"), port)
                port = next(
                    p
                    for p in self.run("pw-link", "-r", REMOTE, "-o").splitlines()
                    if p.startswith(sink + ":") and p.endswith("FL")
                )
                self.link(port, rx + ":lane-0")

        def rendered(s):
            w = worker(s, self.id)
            assert not w["fault"], w
            return w["native"]["samples"] >= 144000

        st = self.wait(rendered, timeout=6)
        meta = worker(st, self.id)["native"]
        print(json.dumps(meta))
        after = self.xruns()
        frames = {k: self.capture(k) for k in receivers}
        at, src = self.capture("generator")
        assert at == meta["first"], (at, meta)
        expected = reference(src.tobytes(), self.n) if self.voice else src
        for i in range(len(expected)):
            expected[i] *= (0.75 if self.voice else -0.5) * min(1, (i + 1) / 240)
        assert max(map(abs, expected)) > 0.01
        errors = 0
        for key, (first, data) in frames.items():
            start = first - at
            assert 0 <= start <= len(expected) - len(data), (
                key,
                start,
                len(data),
                len(expected),
            )
            diff = [
                abs(x - y)
                for x, y in zip(data, expected[start : start + len(data)], strict=True)
            ]
            bad = sum(not d <= 1e-5 for d in diff)
            errors += bad
            print(
                "checked",
                key,
                len(diff),
                "max",
                max(diff),
                "bad",
                bad,
                "nonzero",
                sum(x != 0 for x in data),
            )
        print(
            "xrun delta",
            {
                k: v - before.get(k, 0)
                for k, v in after.items()
                if v != before.get(k, 0)
            },
        )
        assert (
            not errors
            and not meta["late"]
            and all(v == before.get(k, 0) for k, v in after.items())
        )
        self.stop()


if __name__ == "__main__":
    with ExitStack() as stack:
        f = Live(stack, int(sys.argv[1]), sys.argv[2] == "voice")
        try:
            f.live()
        except BaseException:
            evidence = Path(tempfile.mkdtemp(dir=out, prefix="failed-"))
            print("retained", evidence)
            for k in ["generator", "mic", "voice", "discord", "line"]:
                if (f.root / k).exists():
                    shutil.copy(f.root / k, evidence)
            raise
