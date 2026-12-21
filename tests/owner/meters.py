"""Sample meter age relative to the observed private driver cycle."""

import sys, os, json, subprocess, time
from pathlib import Path
from studio import out

pid = int(sys.argv[1])
proc = Path("/proc") / str(pid)
assert (proc / "exe").resolve() == out / "release" / "shoal"
env = dict(
    x.split("=", 1) for x in (proc / "environ").read_text().split("\0") if "=" in x
)
root = Path(env["XDG_RUNTIME_DIR"])
assert (
    root.parent == Path("/tmp")
    and root.name.startswith("shoal-")
    and env.pop("SHOAL_D5_PRIVATE").startswith(str(root / "shoal-m0") + ":")
)
for _ in range(100):
    data = json.loads(
        subprocess.check_output(
            [
                out / "release" / "shoal",
                "--remote",
                root / "shoal-m0",
                "--session",
                "studio",
                "status",
                "--json",
            ],
            env=env,
        )
    )
    now = time.monotonic_ns()
    print(
        json.dumps(
            [
                [
                    w["name"],
                    w["native"]["samples"],
                    (now - w["native"]["progress"]["last"]["nsec"]) / 1e6,
                    w["native"]["meters"]["window"],
                ]
                for w in data["muted_workers"]
            ]
        )
    )
    time.sleep(0.04)
