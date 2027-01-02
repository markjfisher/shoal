"""Opt-in user-manager smoke check. Uses the private owner fixture and a disposable unit."""

import contextlib
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile

# Run from the checkout with the kit and an existing owner fixture.json.
assert __debug__ and len(sys.argv) == 3
kit, fixture = (Path(p).resolve() for p in sys.argv[1:])
with contextlib.ExitStack() as stack:
    out = Path(stack.enter_context(tempfile.TemporaryDirectory(prefix="shoal-login-")))
    os.environ["SHOAL_INSTALLED_TEST"] = str(out)
    shutil.copyfile(fixture, out / "fixture.json")
    (out / "shoal").symlink_to(kit / "shoal-engine")
    (out / "shoal-ladspa").symlink_to(kit / "shoal-ladspa")
    sys.path.insert(0, "tests/owner")
    from check import Preview

    f = Preview(stack)
    f.env.update(SHOAL_D5_PRIVATE=f"{f.socket}:{f.server.pid}")
    cfg = f.root / "shoal/config.toml"
    cfg.write_text('[session]\ndefault="studio.json"\n')
    cli = f.root / ".local/bin/shoal"
    unit = f.root / "data/systemd/user/shoal.service"
    desktop = f.root / "data/applications/shoal.desktop"
    icon = f.root / "data/icons/hicolor/scalable/apps/shoal.svg"
    legacy = f.root / "systemd/user/default.target.wants/shoal.service"
    wanted = f.root / "systemd/user/graphical-session.target.wants/shoal.service"

    def run(*args):
        return sp.check_output(args, env=f.env, cwd=f.root, text=True, timeout=45)

    # --root forces offline unit-file operations using only the fixture's XDG paths.
    offline = ["systemctl", "--user", "--root=/", "--no-reload"]
    run(kit / "install")
    launcher = desktop.read_text().splitlines()
    assert f'Exec="{cli}" gui' in launcher and "Terminal=false" in launcher
    assert (
        "Icon=shoal" in launcher
        and icon.read_bytes() == (kit / "shoal.svg").read_bytes()
    )
    assert unit.is_file() and not wanted.is_symlink()
    assert "PartOf=graphical-session.target" in unit.read_text().splitlines()
    assert any(line.startswith("After=") and "graphical-session.target" in line
               for line in unit.read_text().splitlines())
    legacy.parent.mkdir(parents=True, exist_ok=True)
    legacy.symlink_to(unit)
    assert "reenable shoal.service" in run(kit / "install")
    assert legacy.is_symlink() and not wanted.is_symlink()
    run(*offline, "reenable", unit.name)
    assert not legacy.is_symlink()
    run(kit / "install")
    assert wanted.is_symlink() and wanted.resolve() == unit
    run(*offline, "disable", unit.name)
    assert not wanted.is_symlink()
    print("PASS opt-in installation, upgrade and disable")

    # Use the real foreground launcher and systemd notification protocol. No
    # dependency on desktop PipeWire, user unit files or graphical session.
    name = out.name + ".service"
    data = f.session.read_bytes()
    properties = [
        "--property=" + line
        for line in unit.read_text().splitlines()
        if line.startswith(
            ("Type=", "KillMode=", "TimeoutStartSec=", "TimeoutStopSec=", "Restart=")
        )
    ]
    assert "--property=Type=notify" in properties
    assert "ExecStart=%h/.local/bin/shoal foreground" in unit.read_text()
    try:
        sp.run(
            [
                "systemd-run",
                "--user",
                "--collect",
                "--unit=" + name,
                *properties,
                "--property=UnsetEnvironment=DISPLAY WAYLAND_DISPLAY",
                *(f"--setenv={k}={v}" for k, v in f.env.items()),
                str(cli),
                "foreground",
            ],
            check=True,
            timeout=130,
        )
        state = json.loads(run(cli, "status", "--json"))
        assert state["runtime"]["supervised"] and state["service"] == "active"
        assert state["uuid"] == f.doc["uuid"] and len(f.links()) == 41
        assert all(w["render_permitted"] for w in state["muted_workers"])
        run(cli, "start")
        assert json.loads(run(cli, "status", "--json"))["instance"] == state["instance"]
    finally:
        sp.run(["systemctl", "--user", "stop", name], check=False, timeout=20)
    assert json.loads(run(cli, "status", "--json"))["service"] == "stopped"
    assert not f.session.with_suffix(".running").exists()
    assert f.links() == f.original and f.session.read_bytes() == data
    run(kit / "install", "--uninstall")
    assert not desktop.exists() and not icon.exists()
    assert not cli.is_symlink() and not unit.exists()
    print("PASS headless readiness, studio restoration, single owner and clean stop")
