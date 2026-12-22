"""Exercise the installed importer with a copy of a verified backup. No IPC."""

import sys, os, json, shutil, subprocess as sp, tempfile, fcntl, hashlib
from pathlib import Path

cli = Path(sys.argv[1]).absolute()
backup = Path(sys.argv[2]).resolve()
with tempfile.TemporaryDirectory() as name:
    root = Path(name)
    env = dict(
        PATH="/usr/bin",
        HOME=name,
        XDG_CONFIG_HOME=root / "config",
        XDG_DATA_HOME=root / "data",
        XDG_STATE_HOME=root / "state",
        SHOAL_PLUGIN_CONFIG_HOME=root / "override",
    )

    def run(*args, ok=True):
        r = sp.run([cli, *args], cwd=root, env=env, text=True, capture_output=True)
        assert (r.returncode == 0) == ok, (args, r.stdout, r.stderr)
        return r.stdout

    for name in ("data", "state", "config"):
        shutil.copytree(backup / name, root / name / "shoal")
    cfg = root / "config/shoal"
    lib = root / "data/shoal/racks"
    old = cfg / "racks"
    extra = root / "override/shoal/racks"
    extra.mkdir(parents=True)
    lib.mkdir()
    (blend,) = old.glob("*.json")
    for home, key in ((extra, "Alt"), (lib, "Existing")):
        doc = json.loads(blend.read_bytes())
        doc["root"]["name"] = key
        (home / (hashlib.sha256(key.encode()).hexdigest() + ".json")).write_text(
            json.dumps(doc)
        )
    collision = extra / blend.name
    collision.write_bytes(blend.read_bytes() + b" ")
    run("migrate", backup, "--apply", ok=False)
    collision.write_bytes(blend.read_bytes())
    assert "Blend" in run("migrate", backup)
    dest = lib.parent / "sessions/studio.json"
    assert not dest.exists()
    with blend.with_suffix(".lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        run("migrate", backup, "--apply", ok=False)
    assert not dest.exists()
    bad = root / "corrupt"
    bad.mkdir()
    (bad / "SHA256SUMS").write_text("0" * 64 + "  invalid\n")
    (bad / "invalid").write_bytes(b"corrupt")
    run("migrate", bad, "--apply", ok=False)
    dest.parent.chmod(0o500)
    try:
        run("migrate", backup, "--apply", ok=False)
    finally:
        dest.parent.chmod(0o700)
    assert not dest.exists() and blend.exists()
    # Partial publication from an interrupted import and a kernel file
    # size failure on the next write must both be recoverable.
    studio = backup / "profile/data/shoal/sessions/studio.json"
    dest.write_bytes(studio.read_bytes())
    import resource, signal

    def small():
        signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
        resource.setrlimit(resource.RLIMIT_FSIZE, (1024, 1024))

    r = sp.run(
        [cli, "migrate", backup, "--apply"],
        env=env,
        cwd=root,
        capture_output=True,
        preexec_fn=small,
    )
    assert r.returncode and not (cfg / "config.toml").exists() and blend.exists()
    run("migrate", backup, "--apply")
    run("validate")
    assert (
        dest.read_bytes()
        == (backup / "profile/data/shoal/sessions/studio.json").read_bytes()
    )
    assert (
        len(list(lib.glob("*.json"))) == 3
        and not list(extra.glob("*.json"))
        and not list(old.glob("*.json"))
    )
    stamp = dest.stat()
    assert (
        "Create []" in run("migrate", backup, "--apply")
        and stamp.st_mtime_ns == dest.stat().st_mtime_ns
    )
    run("new", "blank")
    run("save-as", "other")
    run("export", root / "saved.json")
    run("import", root / "saved.json", "third")
    run("export", root / "saved.json", ok=False)
    run("select", "blank", "--apply")
    run("validate")
    assert json.loads(dest.read_bytes())["revision"] == 348
    print(
        "PASS 348 byte identity, collisions, locked refusal, 3 sources, 3 unique templates, idempotence, new, select, save-as, import/export"
    )
