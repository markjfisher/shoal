"""Independent PCM and cycle checks. No search for an alignment offset."""

from array import array
from bisect import bisect_right
import math

FRAMES = 144384


def signal(seed, ch, count, speech=()):
    # A deterministic nonrepeating 32-bit state through this capture. Embed a
    # numbered marker in each 256-frame range, including speech and silence.
    v = seed ^ ((ch + 1) * 0x9E3779B9)
    data = array("f")
    for k in range(count):
        v = (1664525 * v + 1013904223) & 0xFFFFFFFF
        x = v / 2**32 - 0.5
        if speech:
            x = 0.55 * speech[k % len(speech)] + x / 256
        if k % 256 == 0:
            x = (-1 if ch % 2 else 1) * (0.625 + (k // 256) / 8192)
        data.append(x)
    return data


class Score:
    def __init__(self):
        self.failures = []
        self.blocked = []
        self.windows = {}

    def check(self, condition, reason):
        if not condition and reason not in self.failures:
            self.failures.append(reason)

    def require(self, condition, reason):
        if not condition and reason not in self.blocked:
            self.blocked.append(reason)

    def result(self):
        return dict(
            verdict=(
                "failed" if self.failures else "blocked" if self.blocked else "passed"
            ),
            failures=self.failures,
            blocked=self.blocked,
            windows=self.windows,
        )

    def pcm(self, name, actual, expected, tolerance=0):
        self.check(len(actual) == len(expected), name + " sample count")
        first = None
        peak = bad = 0
        for k, (a, b) in enumerate(zip(actual, expected)):
            e = abs(a - b)
            if not e <= tolerance:
                bad += 1
                if first is None:
                    first = [k, a if math.isfinite(a) else "invalid", b]
            peak = max(peak, e)
        self.windows[name] = dict(
            samples=len(actual),
            bad=bad,
            first=first,
            max_error=peak if math.isfinite(peak) else "invalid",
        )
        self.check(not bad, name + " PCM")

    def events(self, name, rows, n, *, limit=1024):
        self.require(len(rows) < limit, name + " trace overflow")
        prev = None
        for r in rows:
            self.require(r["finished"], name + " incomplete record")
            self.check(not r["status"], name + " buffer or render fault")
            self.check(
                (r["num"], r["denom"], r["duration"]) == (1, 48000, n), name + " format"
            )
            self.check(not r["flags"] & 2, name + " xrun")
            if prev:
                if r["driver"] == prev["driver"]:
                    self.check(
                        r["position"] == prev["position"] + prev["duration"],
                        name + " position gap",
                    )
                # A common pause cannot be cleared by resetting all counters.
                delta = r["clock_ns"] - prev["clock_ns"]
                self.require(
                    0 < delta <= (n * 10**9 + 47999) // 48000,
                    name + " unresolved cycle coverage",
                )
            prev = r

    def drivers(self, rows, events, n, *, require_completion=True):
        self.require(not any(t == "!" for t, _, _ in events), "server trace overflow")
        self.check(not any(t == "I" for t, _, _ in events), "incomplete driver cycle")
        starts = {}
        ends = {}
        for t, d, at in events:
            if t in ("C", "I"):
                ends.setdefault(d, []).append((at, t))
            if t == "S":
                starts.setdefault(d, []).append(at)
        last = None
        for r in rows:
            d = r["driver"]
            index = bisect_right(starts.get(d, []), r["ns"]) - 1
            self.require(index >= 0, "driver start unavailable")
            if index < 0:
                continue
            at = starts[d][index]
            if require_completion:
                complete = ends.get(d, [])
                end = bisect_right(complete, (at, "Z"))
                if end == len(complete):
                    self.require(False, "missing cycle completion")
                else:
                    finish, status = complete[end]
                    self.check(
                        status == "C" and (finish - at) * 48000 < n * 10**9,
                        "driver deadline",
                    )
                    self.require(
                        r["ns"] <= finish
                        and (
                            index + 1 == len(starts[d])
                            or finish <= starts[d][index + 1]
                        ),
                        "uncertain cycle boundary",
                    )
                if not last:
                    self.require(index == 0, "initial driver coverage")
            if last:
                old, idx, when = last
                if old == d:
                    self.check(idx + 1 == index, "driver cycles missing or duplicated")
                else:
                    self.require(
                        not any(when < t < at for k in (d, old) for t in starts[k]),
                        "driver assignment ambiguous at transition",
                    )
                    self.require(
                        0 < (at - when) * 48000 <= n * 10**9,
                        "handover exceeds prior cycle",
                    )
            last = (d, index, at)
            self.check((r["ns"] - at) * 48000 < n * 10**9, "source past deadline")

    def edge(self, name, source, rows, actual, expected, start, end, n, tolerance=0):
        # start and end are obligations fixed from topology, never PCM.
        if not (0 <= start < end <= len(source)):
            self.require(False, name + " unanchored")
            return
        self.check(len(rows) == end - start, name + " block count")
        for r, a in zip(rows, source[start:end]):
            self.check(
                (r["driver"], r["clock_ns"], r["position"])
                == (a["driver"], a["clock_ns"], a["position"]),
                name + " cycle disagreement",
            )
        self.pcm(name, actual, expected[start * n : end * n], tolerance)


def injections():
    n = 256
    data = signal(45, 0, 8 * n)
    other = signal(45, 1, 8 * n)
    assert len(set(data[::256])) == 8
    # Rebase exactly at the injected corruption. All reported ticks after
    # the change remain internally contiguous even for the wrong signal.
    events = [
        dict(
            ns=i * 5333333 + 50,
            clock_ns=i * 5333333,
            driver=14 if i < 4 else 74,
            position=i * n if i < 4 else (i - 4) * n,
            flags=0,
            num=1,
            denom=48000,
            duration=n,
            status=0,
            finished=1,
        )
        for i in range(8)
    ]
    at = 4 * n
    for label, y in {
        "ok": data,
        "drop": data[:at] + data[at + n :],
        "duplicate": data[:at] + data[at - n :],
        "stale": data[:at] + data[at - n : at] + data[at + n :],
        "swap": data[:at] + other[at:],
        "one sample": data[:at] + data[at - 1 : -1],
        "previous quantum": data[:at] + data[at - n : -n],
        "invalid": data[:at] + array("f", [float("nan")]) + data[at + 1 :],
    }.items():
        s = Score()
        s.events(label, events, n)
        s.edge(label, events, events, y, data, 0, 8, n)
        print(label, s.result()["verdict"])
        assert s.result()["verdict"] == ("passed" if label == "ok" else "failed")
    paused = [
        dict(e, clock_ns=e["clock_ns"] + (5333334 if i >= 4 else 0))
        for i, e in enumerate(events)
    ]
    s = Score()
    s.events("common", paused, n)
    assert s.blocked
    print("common pause without cycle proof blocked")
    s = Score()
    rows = [dict(e, driver=14) for e in events]
    s.drivers(
        rows,
        [
            (k, 14, e["clock_ns"] + dt)
            for e in events
            for k, dt in (("S", 0), ("C", 100))
        ],
        n,
    )
    assert not s.blocked and not s.failures
    s.drivers(
        rows,
        [("S", 14, e["clock_ns"]) for e in events[:4]]
        + [("S", 14, events[3]["ns"] + 100)]
        + [("S", 14, e["clock_ns"]) for e in events[4:]],
        n,
        require_completion=False,
    )
    assert "driver cycles missing or duplicated" in s.failures
    print("common missed driver cycle failed")
    s = Score()
    s.events(
        "full",
        [
            dict(events[0], ns=i * 5333333 + 50, clock_ns=i * 5333333, position=i * n)
            for i in range(1024)
        ],
        n,
    )
    assert s.result()["verdict"] == "blocked" and "full trace overflow" in s.blocked
    print("overflow blocked")


if __name__ == "__main__":
    injections()
