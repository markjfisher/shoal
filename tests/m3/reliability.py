"""Repeat B windows with a fresh private daemon per batch. Never discard a failure."""

from contextlib import ExitStack, redirect_stdout
import json, os, sys, time, subprocess as sp
from pathlib import Path
from lab import Lab, ask
from boundaries import run


def background(stack):
    other = Lab(stack, 256)
    other.spawn((0, 0, 15))
    other.spawn((1, 15, 0))
    c = 0
    for i, w in enumerate([1] * 3 + [2] * 6, 2):
        other.spawn((i, w, w))
        for j in range(w):
            other.link(0, i, c, j)
            other.link(i, 1, j, c)
            c += 1
    time.sleep(0.2)
    return other


def experiment(out, condition, mode, count):
    out.mkdir(parents=True)
    completed = 0
    failures = 0
    with ExitStack() as stack:
        if condition in ("pinned", "cpu", "mixed"):
            # Limit only this test tree, never the interactive shell or desktop.
            cores = sorted(os.sched_getaffinity(0))[:2]
            assert len(cores) == 2
            os.sched_setaffinity(0, cores)
            if condition in ("cpu", "mixed"):
                loads = []
                for core in cores:
                    p = stack.enter_context(
                        sp.Popen(
                            [
                                "taskset",
                                "-c",
                                str(core),
                                sys.executable,
                                "-c",
                                "import time; end=time.monotonic()+180\nwhile time.monotonic()<end:pass",
                            ]
                        )
                    )
                    stack.callback(p.kill)
                    loads.append(p)

        if condition in ("fixture", "mixed"):
            other = background(stack)
            beats = [ask(p, "b") for p in other.groups]

        def capture(f, k, edges, r):
            nonlocal completed
            for p in f.groups:
                ask(p, "t")
            case = out / f"{completed:03d}"
            case.mkdir()
            for i in f.nodes:
                (case / str(i)).write_bytes((f.root / f"trace-{i}").read_bytes())
            (case / "window.json").write_text(json.dumps(dict(edges=edges, result=r)))
            completed += 1

        with (out / "raw.log").open("w") as log, redirect_stdout(log):
            while completed < count:
                start = completed
                try:
                    run(False, min(20, count - completed), mode=mode, capture=capture)
                except AssertionError:
                    import traceback

                    traceback.print_exc(file=log)
                    if completed == start:
                        raise
                    failures += 1
                    # Restart only after saving the failed window. Count it
                    # against the original sample size. Exit nonzero at end.
                    (out / f"{completed-1:03d}" / "FAILED").touch()
        info = dict(
            condition=condition,
            mode=mode,
            cycles=completed,
            failures=failures,
            affinity=sorted(os.sched_getaffinity(0)),
        )
        if condition in ("fixture", "mixed"):
            info["companion_blocks"] = [
                ask(p, "b")[0][1] - before[0][1]
                for p, before in zip(other.groups, beats)
            ]
            assert min(info["companion_blocks"]) > 0
            for p in list(other.groups):
                other.close(p)
        if condition in ("cpu", "mixed"):
            assert all(p.poll() is None for p in loads)
            info["cpu_ticks"] = [
                sum(map(int, Path(f"/proc/{p.pid}/stat").read_text().split()[13:15]))
                for p in loads
            ]
        (out / "summary.json").write_text(json.dumps(info))
        print(json.dumps(info), flush=True)
    return int(bool(failures))


if __name__ == "__main__":
    out, condition, mode, count = sys.argv[1:]
    assert condition in ("solo", "fixture", "cpu", "pinned", "mixed")
    assert mode in ("child", "local", "direct") and 0 < int(count) <= 80
    sys.exit(experiment(Path(out), condition, mode, int(count)))
