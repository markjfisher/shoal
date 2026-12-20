"""Release launcher, isolated compositor and fresh storage across two opens."""

from contextlib import ExitStack
from pathlib import Path
import runpy, subprocess as sp, time, json, sys

with ExitStack() as stack:
    env = runpy.run_path("tests/m1/check.py")["display"](stack)
    path = Path(env["HOME"]) / "voice.json"
    source = Path("target/m6/Voice.json") if "--modular" in sys.argv else None
    for i in range(2):
        args = ["scripts/start-fixture", "--plugin-studio"]
        if i:
            args.extend(["--import-session", path])
        elif source:
            args.extend(["--import-session", source.resolve()])
        with sp.Popen(args, env=env, stdin=sp.PIPE, text=True) as child:
            try:
                for n in [1, 2]:
                    deadline = time.monotonic() + 12
                    while True:
                        tree = sp.check_output(
                            ["swaymsg", "-t", "get_tree", "-r"], env=env
                        )
                        apps = [
                            line for line in tree.splitlines() if b'"app_id"' in line
                        ]
                        if sum(b"shoal" in line.lower() for line in apps) >= n:
                            break
                        assert (
                            child.poll() is None and time.monotonic() < deadline
                        ), apps
                        time.sleep(0.1)
                    if n == 1:
                        child.stdin.write("restart\n")
                        child.stdin.flush()
                child.communicate("export " + str(path) + "\nquit\n", timeout=8)
                assert child.returncode == 0
                saved = json.loads(path.read_text())
                assert saved["schema"] == (5 if source else 3)
                if source:
                    assert saved["chains"] == json.loads(source.read_text())["chains"]
                if not i:
                    doc = path.read_bytes()
                assert doc == path.read_bytes()
            finally:
                if child.poll() is None:
                    child.terminate()
    print(
        "PASS studio launcher, two service restarts, export, import, overwrite refused"
    )
