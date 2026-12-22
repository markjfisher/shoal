"""Non-destructive import from a verified backup. No graph or service access."""

import contextlib, fcntl, hashlib, json, os, subprocess, time
from pathlib import Path
from __main__ import atomic, load, require, validate


def digest(b):
    return hashlib.sha256(b).hexdigest()


def run(a, config, data, state, engine):
    (source,) = a.args
    source = Path(source).resolve(strict=True)
    manifest = {}
    for line in (source / "SHA256SUMS").read_text().splitlines():
        expected, key = line.split("  ", 1)
        file = source / key
        require(
            source in file.resolve().parents and digest(file.read_bytes()) == expected,
            f"Backup mismatch {key}",
        )
        manifest[key] = expected

    def backup(key):
        b = (source / key).read_bytes()
        require(digest(b) == manifest.get(key), f"Unverified backup entry {key}")
        return b

    prefix = "profile/data/shoal/sessions/studio"
    doc = json.loads(backup(prefix + ".json"))
    validate(source / (prefix + ".json"))
    require(
        not (source / (prefix + ".running")).exists(),
        "Recover interrupted studio before migration",
    )
    uid = doc["uuid"]
    target = data / "sessions/studio.json"
    entries = {}
    retire = {}

    def add(path, b):
        require(not path.is_symlink(), f"Unexpected symlink {path}")
        if path in entries:
            require(entries[path] == b, f"Conflicting sources for {path}")
        if path.exists():
            require(path.read_bytes() == b, f"Conflict at {path}. Nothing overwritten.")
        entries[path] = b

    for path in target.parent.glob("*.json"):
        if path != target and not path.name.endswith(".previous.json"):
            require(load(path)["uuid"] != uid, f"Duplicate UUID in {path}")
    require(
        not target.with_suffix(".running").exists(),
        "Target session interrupted or active",
    )
    for suffix in (".json", ".previous.json", ".holds", ".failed"):
        if prefix + suffix in manifest:
            b = backup(prefix + suffix)
            if suffix == ".holds":
                require(json.loads(b)[0] == uid, "Wrong recovery identity")
            if suffix == ".previous.json":
                validate(source / (prefix + suffix))
            add(target.with_suffix(suffix), b)
        elif target.with_suffix(suffix).exists():
            raise ValueError(f"Unexpected recovery file {suffix}")
    camera = f"profile/state/shoal/{uid}.json"
    if camera in manifest:
        add(state / (uid + ".json"), backup(camera))
    roots = [config, data]
    if override := os.environ.get("SHOAL_PLUGIN_CONFIG_HOME"):
        require(Path(override).is_absolute(), "Invalid plugin override")
        roots.append(Path(override) / "shoal")
    for folder in ("config", "data", "profile/plugins/shoal", "profile/config/shoal"):
        roots.append(source / folder)
    canonical = (data / "racks").resolve()
    for root in dict.fromkeys(roots):
        folder = (root / "racks").resolve()
        print("Inventory", folder)
        for path in sorted(folder.glob("*.json")):
            require(not path.is_symlink(), "Select regular rack documents")
            b = (
                backup(str(path.relative_to(source)))
                if source in path.parents
                else path.read_bytes()
            )
            subprocess.run([engine, "--validate-rack", path], check=True)
            name = json.loads(b)["root"]["name"]
            file = digest(name.encode()) + (
                ".previous.json" if path.name.endswith(".previous.json") else ".json"
            )
            print(" ", name, digest(b))
            add(canonical / file, b)
            if source not in path.parents and path != canonical / file:
                retire[path] = b
    # Folder preferences belong to this machine. Do not infer trust from a document.
    for root in dict.fromkeys(roots):
        for path in root.glob("*-folders.json"):
            print("Local trust unchanged", path, load(path))
    if not a.config.exists():
        add(
            a.config,
            b'[session]\ndefault = "studio.json"\n[service]\nrestore_routes = true\n[logging]\nlevel = "info"\n',
        )
    else:
        from __main__ import settings

        require(
            settings(a.config, None)["file"] == str(target),
            "Existing config selects a different default",
        )
    print(
        uid,
        "revision",
        doc["revision"],
        "routes",
        len(doc["routes"]),
        "positions",
        sum(n["position"] is not None for n in doc["nodes"]),
        "views",
        len(doc["bookmarks"]),
    )
    pending = {p: b for p, b in entries.items() if not p.exists()}
    print("Create", list(map(str, pending)), "archive legacy", list(map(str, retire)))
    if not a.apply or not (pending or retire):
        return
    with contextlib.ExitStack() as stack:
        for path in sorted(
            {target, *retire, *[p for p in entries if p.parent == canonical]}
        ):
            path.parent.mkdir(parents=True, exist_ok=True)
            lock = stack.enter_context(path.with_suffix(".lock").open("a"))
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        journal = state / "backups" / ("migration-" + str(time.time_ns()))
        for i, (p, b) in enumerate(retire.items()):
            atomic(journal / str(i), b)
        record = {
            "create": {str(p): digest(b) for p, b in pending.items()},
            "archive": [str(p) for p in retire],
            "source": str(source),
        }
        atomic(journal / "manifest.json", json.dumps(record, indent=2).encode())
        print("Recovery journal", journal)
        for p, b in pending.items():
            if p != a.config:
                atomic(p, b)
        for p, b in entries.items():
            if p != a.config:
                require(p.read_bytes() == b, f"Changed destination {p}")
        validate(target)
        for p, b in retire.items():
            require(p.read_bytes() == b, "Library changed during migration")
            p.unlink()
            fd = os.open(p.parent, os.O_DIRECTORY)
            try:
                os.fsync(fd)
            finally:
                os.close(fd)
        if a.config in pending:
            atomic(a.config, pending[a.config])
        atomic(journal / "complete", b"ok")
