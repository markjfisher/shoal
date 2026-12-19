"""C1 document and recovery checks. No desktop or default remote."""

from contextlib import ExitStack
from copy import deepcopy
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

cli = Path("target/release/shoal").resolve()
v1 = Path("tests/m2/sessions/v1.json")
v2 = Path("tests/m3/sessions/studio.json")


def read(p):
    return json.loads(p.read_bytes())


def call(env, *args, code=0):
    r = subprocess.run([cli, *args], env=env, text=True, capture_output=True, timeout=5)
    assert r.returncode == code, (args, r.stdout, r.stderr)
    return r.stdout + r.stderr


def offline(root):
    env = dict(HOME=root, XDG_DATA_HOME=root / "data", XDG_STATE_HOME=root / "state")
    path = root / "data/shoal/sessions/review.json"
    backup = path.with_suffix(".previous.json")

    def files():
        return [
            (p, p.stat().st_ino, p.stat().st_mtime_ns, p.read_bytes())
            for p in sorted(root.rglob("*"))
            if p.is_file()
        ]

    call(env, "--import", v1, "review")
    original = path.read_bytes()
    call(env, "--validate", "tests/m3/sessions/mono.json")
    old = read(path)
    assert old == dict(read(v1), uuid=old["uuid"], revision=0)
    before = files()
    command = call(env, "--preview-upgrade", "review").splitlines()[-1].split()
    assert command == ["--upgrade", "review", old["uuid"], "0"]
    call(env, *command[:-1], "1", code=1)
    call(env, *command[:2], read(v1)["uuid"], "0", code=1)
    assert files() == before
    marker = path.with_suffix(".running")
    marker.write_text(old["uuid"])
    assert "Unclean" in call(env, *command, code=1)
    marker.unlink()
    call(env, *command)
    assert read(path) == dict(old, revision=1, schema=2, racks=[])
    assert backup.read_bytes() == original
    before = files()
    call(env, *command, code=1)
    call(env, *command[:-1], "1")
    call(env, "--preview-upgrade", "review")
    assert files() == before
    print(
        "PASS migration v1 → v2, stale/unclean refusals, unchanged preview and repeat, exact v1 backup"
    )
    for source in (v1, v2):
        expected = read(source)
        uuids = {expected["uuid"]}
        current = source
        for i in range(10):
            name = f'doc{expected["schema"]}-{i}'
            call(env, "--import", current, name)
            current = root / f"{name}.json"
            call(env, "--export", name, current)
            doc = read(current)
            assert doc["uuid"] not in uuids
            uuids.add(doc["uuid"])
            assert doc == dict(expected, uuid=doc["uuid"], revision=0)
        print(
            "PASS schema",
            expected["schema"],
            "10 imports/exports, 10 distinct new namespaces",
        )

    before = files()
    plan = call(env, "--preview-racks", v2)
    assert all(
        x in plan
        for x in ["1×1", "2×2", "3×2", "Paused · Owner paused", "0 workers started"]
    )
    assert files() == before
    doc = read(v2)
    draft = root / "draft.json"

    def put(value):
        draft.write_text(json.dumps(value))

    for key, value in [
        ("schema", 3),
        ("racks", None),
        ("racks", []),
        ("worker_pid", 123),
        ("racks.0.plan.outputs.0.mute", 1),
        ("racks.0.plan.inputs.0.gain_db", 25),
        ("racks.0.plan.outputs.0.trim_db", -91),
        ("racks.0.plan.outputs.0.sends.0.coefficient", 1.1),
        ("racks.0.plan.outputs.0.dry_input", doc["uuid"]),
        ("racks.0.plan.id", "BAD"),
        ("racks.0.plan.inputs.0.port.id", doc["racks"][0]["plan"]["id"]),
        (
            "racks.2.plan.stages.0.stage.gain.source",
            doc["racks"][2]["plan"]["stages"][1]["id"],
        ),
        ("routes.4.input.port", doc["routes"][5]["output"]["port"]),
        ("routes.4.input.channel", "FL"),
        ("routes.4.input.media", "midi"),
        ("routes.4.input.port", "unknown"),
        ("racks.0.plan.applied", True),
        ("nodes.7.selector.rack.id", doc["uuid"]),
    ]:
        bad = deepcopy(doc)
        obj = bad
        parts = key.split(".")
        for part in parts[:-1]:
            obj = obj[int(part) if part.isdigit() else part]
        obj[parts[-1]] = value
        put(bad)
        call(env, "--validate", draft, code=2)
    put(dict(read(v1), racks=[]))
    call(env, "--validate", draft, code=2)
    print("PASS 19 invalid documents refused")
    doc["racks"][2]["plan"]["inputs"].reverse()
    put(doc)
    before = files()
    diff = call(env, "--preview-racks", v2, draft)
    assert "Reshape" in diff and "Affected route feed" in diff and files() == before
    doc["routes"][4]["output"] = doc["routes"][5]["output"]
    put(doc)
    assert "feedback" in call(env, "--preview-racks", draft, code=1)
    print("PASS non-writing shape diff and muted feedback refusal")


def private():
    m0 = runpy.run_path("tests/m0/check.py")
    with ExitStack() as stack:
        server, cmd, run, start, dump, root, env, diag = m0["fixture"](stack)
        socket = root / m0["REMOTE"]
        env["XDG_DATA_HOME"] = root / "data"
        session = root / "data/shoal/sessions/test.json"
        cmd("a")
        call(env, "--import", v2, "test")
        before = session.read_bytes()
        response = json.loads(
            call(env, "--remote", socket, "--dry-run", v2, "--json", code=1)
        )
        assert "no verified worker" in str(response["plan"])
        assert "Paused" in str(response["plan"])
        assert "Rack activation unavailable" in call(
            env, "--remote", socket, "--session", "test", "serve", code=4
        )
        assert session.read_bytes() == before
        assert not session.with_suffix(".running").exists()
        assert not [r for r in cmd("a") if r[2] != "Client"]
        print(
            "PASS private preview and service refusal, zero non-client topology events"
        )


if __name__ == "__main__":
    assert sys.argv[1:] in ([], ["--private"])
    with tempfile.TemporaryDirectory() as tmp:
        offline(Path(tmp))
    if sys.argv[1:]:
        private()
