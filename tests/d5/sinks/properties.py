"""Private single-adapter control. Keep metadata probes separate from actual audio."""

from array import array
from contextlib import ExitStack
from pathlib import Path
import json, sys, time, struct, zlib, tarfile
from tempfile import TemporaryDirectory

sys.path.insert(0, "tests/d5")
import live
from contract import capture
from identity import FRAMES, Score, signal
from lab import Lab, REMOTE

base = Path("target/monitor-properties")
evidence = Path("docs/reports/monitor-properties")
profiles = {
    "omitted": "",
    "passthrough": "monitor.passthrough=true",
    "volumes": "monitor.channel-volumes=true",
    "both": "monitor.passthrough=true monitor.channel-volumes=true",
}


def run(profile, markers):
    n = 1024
    target = base / (profile + ("-tags" if markers else ""))
    live.out = base
    seed = 0x44550000 + n + 1
    pcm = signal(seed, 0, 240000)
    with ExitStack() as stack:
        f = Lab(stack, n, audit_cycles=True)
        assert not f.links()
        f.voice = True
        f.p = None
        f.events = []
        f.names = {}
        f.env["SHOAL_D5_IDENTITY"] = str(f.root / "identity")
        (f.root / "identity").write_bytes(pcm.tobytes())
        if markers:
            f.env["SHOAL_LATENCY_MARKERS"] = "1"
        f.run(
            "pw-cli",
            "-r",
            REMOTE,
            "create-node",
            "adapter",
            "{ factory.name=support.null-audio-sink node.name=probe_mic object.linger=true media.class=Audio/Source/Virtual audio.position=[ FL FR ] adapter.auto-port-config={ mode=dsp monitor=true position=preserve } "
            + profiles[profile]
            + " }",
        )
        for key in ("generator", "receiver"):
            f.names[key] = live.Live.probe(f, key, key == "generator", 5).pid

        def snapshot():
            items = f.dump()
            ids = {
                o["id"]
                for o in items
                if o["type"].endswith(":Node")
                and o["info"]["props"]["node.name"]
                in ("probe_mic", "generator", "receiver")
            }
            assert len(ids) == 3
            return [
                o
                for o in items
                if o["type"].endswith(":Link")
                or o["id"] in ids
                or (
                    o["type"].endswith(":Port") and o["info"]["props"]["node.id"] in ids
                )
            ]

        props = next(
            o["info"]["props"]
            for o in snapshot()
            if o["info"]["props"].get("node.name") == "probe_mic"
        )
        for flag in profiles[profile].split():
            assert props[flag.split("=")[0]] is True
        target.mkdir()
        meta = dict(
            profile=profile,
            markers=markers,
            seed=seed,
            quantum=n,
            xruns_before=f.xruns(),
        )
        for src, dst in [
            ("generator:lane-0", "probe_mic:input_FL"),
            ("probe_mic:capture_FL", "receiver:lane-0"),
        ]:
            start = time.monotonic_ns()
            f.run("pw-link", "-r", REMOTE, src, dst)
            f.events.append([start, time.monotonic_ns(), src, dst])
        with (f.root / "generator").open("rb", buffering=0) as file:
            deadline = time.monotonic() + 5
            while True:
                file.seek(0)
                done, err = struct.unpack("=II", file.read(8))
                assert not err and time.monotonic() < deadline
                if done * n >= FRAMES + n:
                    break
                time.sleep(0.005)
        meta.update(snapshot=snapshot(), xruns_after=f.xruns())
        capture(f, target, meta)
    return target


def score(folder):
    m = json.loads((folder / "trace.json").read_text())
    n = m["quantum"]
    s = Score()
    count = FRAMES // n
    pcm = signal(m["seed"], 0, FRAMES)
    src = m["traces"]["generator"]
    rx = m["traces"]["receiver"]
    ev = m["server"]
    assert len(src) > count
    s.drivers(src[:count], ev, n)
    for key, stream in m["traces"].items():
        s.events(key, stream, n)
        done, err, peak = m["headers"][key]
        s.check(not err and peak * 48000 < n * 10**9, key + " probe failure or late")
        s.check(
            all(r["outputs" if key == "generator" else "inputs"] == 1 for r in stream),
            key + " plane",
        )
    s.check(m["xruns_before"] == m["xruns_after"], "xrun")

    def data(key):
        return array("f", zlib.decompress((folder / key).read_bytes()))

    s.pcm("generator", data("generator")[:FRAMES], pcm)
    active = [t for k, i, t in ev if k == "A"]
    assert len(active) == 2
    for t, (begin, end, *_) in zip(active, m["links"]):
        s.require(begin <= t <= end, "ambiguous activation")
    start = sum(r["ns"] < active[1] for r in src)
    s.require(
        any(
            k == "S"
            and i == src[start]["driver"]
            and active[1] <= t <= src[start]["ns"]
            for k, i, t in ev
        ),
        "mid-cycle",
    )
    stream = [r for r in rx if r["ns"] < src[count]["ns"]]
    actual = data("receiver")[: len(stream) * n]
    s.edge("receiver", src[:count], stream, actual, pcm, start, count, n)
    nodes = {
        o["id"]: o["info"]["props"]["node.name"]
        for o in m["snapshot"]
        if o["type"].endswith(":Node")
    }
    latency = {}
    for o in m["snapshot"]:
        info = o["info"]
        if o["type"].endswith(":Port"):
            p = info["props"]
            if p["port.name"] in ("input_FL", "capture_FL", "lane-0"):
                latency[nodes[p["node.id"]] + ":" + p["port.name"]] = info["params"][
                    "Latency"
                ]
    mic = next(
        o["info"]
        for o in m["snapshot"]
        if o["info"]["props"].get("node.name") == "probe_mic"
    )
    props = mic["params"]["Props"][0]
    params = props["params"]
    return dict(
        s.result(),
        channel_volumes=params[params.index("monitor.channel-volumes") + 1],
        channel_gains=props["channelVolumes"],
        process_latency=mic["params"]["ProcessLatency"],
        driver=list({nodes[r["driver"]] for r in src}),
        latency=latency,
        first=start,
        first_zero=not any(actual[:n]),
        rest_previous=actual[n:] == pcm[start * n : FRAMES - n],
    )


def replay():
    with TemporaryDirectory() as td, tarfile.open(
        evidence / "captures.tar.xz"
    ) as archive:
        archive.extractall(td, filter="data")
        results = {p.name: score(p) for p in sorted(Path(td).iterdir())}
        assert set(results) == {
            name + suffix for name in profiles for suffix in ("", "-tags")
        }
        assert results == json.loads((evidence / "results.json").read_text())
        for name, r in results.items():
            print(
                name,
                r["verdict"],
                r["failures"],
                r["blocked"],
                "first zero",
                r["first_zero"],
                "remaining previous",
                r["rest_previous"],
            )
        print(
            "Archived observations reproduced. All eight unshifted comparisons failed."
        )


if __name__ == "__main__":
    if sys.argv[1:] == ["replay"]:
        replay()
        sys.exit(0)
    assert len(sys.argv) in (2, 3) and sys.argv[2:] in ([], ["tags"])
    path = run(sys.argv[1], sys.argv[2:] == ["tags"])
    result = score(path)
    print(json.dumps(result))
    assert result["verdict"] == "passed", result["verdict"]
