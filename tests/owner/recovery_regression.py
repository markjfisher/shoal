"""Exercise the recovery scorer against altered copies of the saved stall."""

from contextlib import redirect_stdout
import gzip
from io import StringIO
import json
from pathlib import Path
import tempfile
from replay_fault import score_fault
from studio import out


def check():
    source = out / "r-stall"
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        for name in ("source.gz", "healthy.gz", "target.gz"):
            (folder / name).symlink_to(source / name)

        def reject(label, change):
            with gzip.open(source / "events.gz") as f:
                recording = json.load(f)
            change(recording)
            with gzip.open(folder / "events.gz", "wt") as f:
                json.dump(recording, f)
            try:
                with redirect_stdout(StringIO()):
                    score_fault(folder)
            except AssertionError:
                print("Rejected", label)
            else:
                raise AssertionError(label)

        def remove_proof(m):
            m["edges"].remove(next(r for r in m["edges"] if r[1] == 25))

        reject("missing obligation snapshot", remove_proof)
        reject(
            "early authority",
            lambda m: m["replacement"]["muted_workers"][0].update(
                render_permitted=True
            ),
        )
        reject(
            "changed peer generation",
            lambda m: m["incident"]["muted_workers"][1].update(generation=0),
        )
        reject(
            "lost applied state",
            lambda m: m["detached"]["muted_workers"][1].update(applied_sequence=0),
        )
        reject(
            "replaced surviving link",
            lambda m: m["after"]["routes"][3]["links"][0].update(serial=0),
        )
        reject(
            "external replacement",
            lambda m: m["replacement"]["routes"][1]["links"][0].update(
                owner="external"
            ),
        )
        reject("missing peer cycle", lambda m: m["healthy-trace"].pop(35))

        def remove_first_applied(m):
            worker = m["new"]["muted_workers"][0]["native"]
            at = worker["first"] + worker["applied_at"]
            rows = m["target-trace"]
            rows.remove(next(r for r in rows if r[0] > m["rearm"] and r[2] == at))

        reject("missing first restoration cycle", remove_first_applied)


if __name__ == "__main__":
    check()
