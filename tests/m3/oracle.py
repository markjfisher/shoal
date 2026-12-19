"""Counterexamples and positive controls for the offline trace reader."""

import json
from pathlib import Path
from decode import reference, classify, ZERO, HEADER, PLANE, decode
from tempfile import TemporaryDirectory


def original():
    with Path("docs/reports/M3-slice-B/churn.jsonl").open() as f:
        original = json.loads(next(f))
    sink = original["nodes"][1]
    assert sink["id"] == 1
    n = sink["n"]
    first = sink["first"]

    def replay(shifted):
        mismatches = 0
        peak = 0
        markers = []
        for i in range(sink["blocks"]):
            at = first + i * n
            expected = reference(0, at, True)
            actual = reference(0, at - n if i in shifted else at, True)
            for k, (x, y) in enumerate(zip(expected, actual)):
                if y != x:
                    mismatches += 1
                peak = max(peak, abs(x - y))
                if abs(y) > 0.2:
                    markers.append(at + k)
        return dict(
            shifted=sorted(shifted), bad=mismatches, error=peak, markers=markers
        )

    # These are simulations, not recovered per-block evidence.
    for shifted in [set(range(4, 15)) | {19, 20, 21}, set(range(4, 16)) | {19, 20}]:
        result = replay(shifted)
        assert result["bad"] == sink["bad"] and result["error"] == sink["error"]
        assert result["markers"] == sink["markers"][0]
        print(json.dumps(result))
    continuous = replay(set(range(4, 22)))
    assert continuous["bad"] == 4608
    print(json.dumps(continuous))
    for delta in (-512, -256, -1, 1, 256, 512):
        assert (
            classify(reference(0, first + delta, True), 0, first, True)
            == f"offset {delta}"
        )
    assert classify(reference(1, first, True), 0, first, True) == "channel 1"
    assert classify(reference(0, first, False), 0, first, True) == "wrong gain"
    assert classify(ZERO, 0, first, True) == "silence"


def controls():
    # A known-good direct path and a damaged COPY of its receive record.
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        nodes = [dict(id=i, n=256, blocks=5, samples=1280, bad=0) for i in (0, 1)]
        doc = dict(result=dict(nodes=nodes), edges=[(0, 1, j, j) for j in range(6)])
        (folder / "window.json").write_text(json.dumps(doc))

        def trace(damaged):
            with (folder / str(int(damaged))).open("wb") as f:
                for k in range(5):
                    at = k * 256
                    f.write(
                        HEADER.pack(
                            at,
                            0,
                            1,
                            2,
                            3,
                            at + int(damaged and k == 3),
                            0,
                            14,
                            int(damaged and k >= 3),
                            63,
                        )
                    )
                    for j in range(6):
                        samples = reference(j, at, False)
                        if damaged and j == 0:
                            if k in (1, 2):
                                samples = reference(j, at - 256, False)
                            if k == 3:
                                samples = reference(1, at, False)
                            if k == 4:
                                samples = reference(j, at + 1, False)
                        f.write(PLANE.pack(*samples))

        trace(False)
        trace(True)
        result = decode(folder)
        assert result["counts"]["oracle_disagreements"] == 1
        assert result["counts"]["transition"] == result["counts"]["clock_moved"] == 1
        assert [(v["kind"], v["duplicate"]) for v in result["issues"]] == [
            ("offset -256", True),
            ("offset -256", False),
            ("channel 1", False),
            ("offset 1", False),
        ]
        print(json.dumps(result["counts"]))


if __name__ == "__main__":
    controls()
    original()
