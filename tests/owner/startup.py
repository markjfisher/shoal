"""Slow initial publication and saved fault recovery on disposable PipeWire."""

from repatch import ExitStack, Repatch, deepcopy
from pathlib import Path
import hashlib
import json
import os
import subprocess
import tempfile
import uuid
import sys

# Hide the installed bundle so discovery never sees two copies of its ID.
if sys.argv[1:] != ["--private"]:
    os.execvp(
        "bwrap",
        [
            "bwrap",
            "--die-with-parent",
            "--unshare-net",
            "--ro-bind",
            "/",
            "/",
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--ro-bind",
            "/usr/lib/vst3/ZamAutoSat.vst3/Contents/x86_64-linux/ZamAutoSat.so",
            "/tmp/fixture.so",
            "--tmpfs",
            "/usr/lib/vst3",
            sys.executable,
            "-Bu",
            __file__,
            "--private",
        ],
    )


def fixture(root):
    # A real Linux module with a delayed constructor and a synthetic bridge
    # companion. No Wine, display, or owner profile is used.
    bundle = root / "yabridge/ZamAutoSat.vst3"
    loader = bundle / "Contents/x86_64-linux/ZamAutoSat.so"
    link = bundle / "Contents/x86_64-win" / bundle.name
    target = root / "drive_c/Program Files/Common Files/VST3" / bundle.name
    for file in (loader, link, target):
        file.parent.mkdir(parents=True)
    target.write_bytes(b"private")
    link.symlink_to(target)
    module = Path("/tmp/fixture.so")
    assert module.is_file()
    subprocess.run(
        [
            "cc",
            f'-DSTALL="{root / "stall"}"',
            "-shared",
            "-fPIC",
            "-o",
            loader,
            "-x",
            "c",
            "-",
            "-x",
            "none",
            "-Wl,--no-as-needed",
            module,
        ],
        input=b"""
#include <unistd.h>
#include <stdlib.h>
__attribute__((constructor)) static void delay(void) {
    if (getenv("SHOAL_D5_CHILD") && !unlink(STALL)) sleep(12);
    usleep(850000);
}
""",
        check=True,
    )
    h = hashlib.sha256()
    for p in (loader, link):
        h.update(os.fsencode(p.relative_to(bundle)) + b"\0")
        if p == link:
            h.update(b"yabridge-v1\0" + os.fsencode(target) + b"\0")
        h.update(hashlib.sha256(p.read_bytes()).hexdigest().encode())
    (plugin,) = json.loads(
        subprocess.check_output(
            ["target/studio-kit/shoal-ladspa", "probe", bundle, h.hexdigest()],
            env={"HOME": root, "PATH": os.environ["PATH"]},
        )
    )
    return plugin


def setup(doc, plan):
    doc.update(schema=6, chains=[])
    for i in range(4):
        rack = doc["racks"][0]
        if i:
            rack = deepcopy(rack)
            rack["name"] = f"Test {i}"
            r = rack["plan"]
            r["id"] = str(uuid.uuid4())
            r["inputs"][0]["port"]["id"] = str(uuid.uuid4())
            r["outputs"][0]["port"]["id"] = str(uuid.uuid4())
            r["outputs"][0]["sends"][0]["source"] = r["inputs"][0]["port"]["id"]
            doc["racks"].append(rack)
            doc["nodes"].append(
                dict(key=r["id"], position=None, selector=dict(rack=dict(id=r["id"])))
            )
        r = rack["plan"]
        rid = r["id"]
        ports = [r["inputs"][0]["port"]]
        pid = str(uuid.uuid4())
        proc = dict(
            id=pid,
            plugin=plugin,
            inputs=[],
            outputs=[],
            controls={
                pin["key"]: p["default"]
                for pin, p in zip(plugin["lv2"]["pins"], plugin["ports"])
                if p["input"] and not p["audio"]
            },
        )
        steps = [rid, pid, rid] if i else [rid, rid]
        graph = dict(
            id=rid,
            inputs=ports,
            outputs=ports,
            nodes=[dict(id=pid, name="Effect", kind="plugin")] if i else [],
            cables=[
                {"from": [a, 0], "to": [b, 0], "weight": 1}
                for a, b in zip(steps, steps[1:])
            ],
        )
        doc["chains"].append(
            dict(rack=rid, processors=[proc] if i else [], network=graph)
        )


with ExitStack() as stack:
    root = Path(stack.enter_context(tempfile.TemporaryDirectory()))
    plugin = fixture(root)
    stall = root / "stall"
    stall.touch()
    f = Repatch(
        stack,
        setup,
        vst3=root / "yabridge",
        display=dict(SHOAL_AUTO_ACTIVATE="1"),
    )

    def queued(s):
        workers = s["muted_workers"]
        assert not s["studio"]["runners"]
        stages = [w.get("plugin_startup") for w in workers]
        assert stages.count("loading") <= 1, stages
        return stages.count("queued") == 2 and (workers[0]["native"] or {}).get(
            "received"
        )

    rows = f.wait(queued)["muted_workers"]
    held = next(w["id"] for w in rows if w.get("plugin_startup") == "loading")
    assert all(
        not w["render_permitted"] for w in rows if w.get("plugin_startup") == "queued"
    )
    print("PASS one loading, two queued, ordinary rack ready")

    def complete(s):
        assert not s["studio"]["runners"] and not s["studio"]["faults"]
        assert (
            sum(w.get("plugin_startup") == "loading" for w in s["muted_workers"]) <= 1
        )
        for w in s["muted_workers"]:
            if w["id"] == held:
                if not w["fault"]:
                    return False
                assert "initialisation timed out" in w["fault"], w["fault"]
            else:
                assert not w["fault"], w["fault"]
                if not (w["native"] or {}).get("received"):
                    return False
        return True

    f.wait(complete, timeout=15)
    f.stop()
    print("PASS timeout releases slot without launching offline copy")
    saved = f.session.read_bytes()
    reason = "Processor timeout · 8 s"
    failed = f.session.with_suffix(".failed")
    failed.write_text(json.dumps({held: reason}))
    f.p = f.start(
        *f.base, "serve-live", str(f.server.pid), hashlib.sha256(saved).hexdigest()
    )
    f.wait(lambda s: not s["studio"]["scanning"], timeout=15)
    f.edit("activate")
    s = f.wait(lambda s: s["muted_workers"][0]["state"] == "bound")
    assert s["studio"]["faults"][held] == reason
    assert next(w for w in s["muted_workers"] if w["id"] == held)["restart_required"]
    f.edit("rack-restart", held)
    s = f.wait(
        lambda s: all((w["native"] or {}).get("received") for w in s["muted_workers"]),
        timeout=10,
    )
    assert not s["studio"]["faults"] and not s["studio"]["runners"]
    assert not failed.exists() or not json.loads(failed.read_bytes())
    assert f.session.read_bytes() == saved
    f.stop()
    print(
        "PASS saved offline fault held across activation and cleared by one reviewed restart"
    )
