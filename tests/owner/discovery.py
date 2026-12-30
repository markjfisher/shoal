"""Staged kit, disposable private PipeWire graph. No vendor binaries required."""

from repatch import Repatch, ExitStack
from pathlib import Path
import subprocess, hashlib, json, statistics, sys, tempfile, time, uuid

sys.path.insert(0, "tests/m4")
from catalogue import index, request

amp = Path("/usr/lib/ladspa/amp.so")
binary = amp.read_bytes()


def compact(obj):
    return json.dumps(obj, separators=(",", ":")).encode()


def pressure(home, cache, count):
    # Synthetic descriptor shapes with the measured Pigments bank size.
    # These inert bundles are never instantiated. Only the private cache
    # supplies their descriptors, just as on a warm scan.
    entries = json.loads(cache.read_bytes())
    root = home / ".vst3"
    root.mkdir(exist_ok=True)
    ports = [
        dict(
            name=f"Parameter key {i:04d}",
            audio=False,
            input=True,
            min=0.0,
            max=1.0,
            default=0.12345678,
            integer=False,
            toggle=False,
            logarithmic=False,
        )
        for i in range(2471)
    ]
    pins = [
        dict(key=f"param-{i}", kind="control", unit="normalised") for i in range(2471)
    ]
    ports.append(dict(ports[0], name="Output", input=False, audio=True))
    pins.append(dict(key="out-1", kind="audio", unit=""))
    for j in range(count):
        bundle = root / f"Instrument{j:02}.vst3"
        bundle.mkdir(exist_ok=True)
        data = str(j).encode()
        (bundle / "fixture").write_bytes(data)
        digest = hashlib.sha256(
            b"fixture\0" + hashlib.sha256(data).hexdigest().encode()
        ).hexdigest()
        d = dict(
            format="VST3",
            name=bundle.stem,
            label=f"{j:032X}",
            maker="Test",
            uid=0,
            sha256=digest,
            ports=ports,
            lv2=dict(
                midi=True, stateful=True, editor=True, latency=0, factory={}, pins=pins
            ),
        )
        entries["results"]["events-2-" + digest] = dict(Ok=[d])
    print(count, "synthetic descriptors, bytes each", len(compact(d)))
    cache.write_bytes(compact(entries))
    assert cache.stat().st_size < 20 * 1024**2


def measure(f, label, started):
    s = f.wait(lambda s: not s["studio"]["scanning"], timeout=40)
    elapsed = time.monotonic() - started
    meta = s["studio"]["catalog"]
    assert "entries" not in meta and len(meta["diagnostics"]) <= 32
    t = time.monotonic()
    rows, size = index(f, meta)
    ms = (time.monotonic() - t) * 1000
    view, frame = request(f, "canvas")
    assert view["code"] <= 1 and "entries" not in view["studio"]["catalog"], view.get(
        "message"
    )
    mem = Path(f"/proc/{f.p.pid}/status").read_text()
    peak = int(mem.split("VmHWM:")[1].split()[0])
    rss = int(mem.split("VmRSS:")[1].split()[0])
    print(
        label,
        "seconds",
        round(elapsed, 3),
        "libraries/plugins/bytes",
        meta["libraries"],
        len(rows),
        meta["used"],
        "index bytes/ms",
        size,
        round(ms, 2),
        "canvas",
        frame,
        "RSS/peak KiB",
        rss,
        peak,
        "limits hit",
        meta["exhausted"],
        "skipped",
        meta["skipped"],
    )
    return meta, rows


def scan(f):
    for _ in range(10):
        result = f.edit(
            "rack-plugin",
            json.dumps(dict(scan=dict(folder=None, retry=False))),
            allow=(0, 3),
        )
        if not result["code"]:
            return
    raise AssertionError(result)


def run(stack):
    home = Path(
        stack.enter_context(tempfile.TemporaryDirectory(prefix="shoal-catalog-"))
    )
    folder = home / ".ladspa"
    folder.mkdir()
    desc = json.loads(
        subprocess.check_output(
            [
                "target/studio-kit/shoal-ladspa",
                "probe",
                amp,
                hashlib.sha256(binary).hexdigest(),
            ]
        )
    )
    processor = str(uuid.uuid4())

    def setup(doc, plan):
        lanes = [plan["inputs"][0]["port"]["id"]]
        instance = dict(
            id=processor,
            plugin=next(d for d in desc if d["label"] == "amp_mono"),
            controls={"p0": 1.0},
            inputs=lanes,
            outputs=lanes,
        )
        doc.update(schema=6, chains=[dict(rack=plan["id"], processors=[instance])])

    f = Repatch(stack, setup, vst3=home, display={"LADSPA_PATH": str(folder)})
    pid = f.pid
    meta, _ = measure(f, "baseline", time.monotonic())
    for n in range(500):
        (folder / f"{n:04}.so").write_bytes(binary + n.to_bytes(4, "little"))
    start = time.monotonic()
    scan(f)
    assert f.call("status")["studio"]["scanning"]
    index(f, meta)
    cold, rows = measure(f, "cold", start)
    assert cold["count"] >= 1024 and cold["generation"] != meta["generation"]
    assert request(f, "catalog-descriptor", meta["generation"])[0]["code"] == 2
    assert request(f, "catalog-index", meta["generation"])[0]["code"] == 2
    selected = next(
        i for i, r in enumerate(rows) if r["path"] == str(folder / "0000.so")
    )
    reply, _ = request(f, "catalog-descriptor", cold["generation"], selected)
    assert reply["descriptor"]["sha256"] == rows[selected]["sha256"]
    start = time.monotonic()
    scan(f)
    warm, again = measure(f, "warm", start)
    assert again == rows and not warm["exhausted"]
    (folder / "0000.so").write_bytes(binary + b"replacement")
    scan(f)
    changed, new = measure(f, "changed", time.monotonic())
    assert new[selected]["sha256"] != rows[selected]["sha256"]
    assert f.wait()["muted_workers"][0]["pid"] == pid
    f.stop()
    cache = f.session.with_suffix(".ladspa-cache")
    for count in [8, 16, 32]:
        pressure(home, cache, count)
        start = time.monotonic()
        f.p = f.start(
            *f.base,
            "serve-live",
            str(f.server.pid),
            hashlib.sha256(f.session.read_bytes()).hexdigest(),
        )
        meta, rows = measure(f, "pressure", start)
        admitted = sum(row["maker"] == "Test" for row in rows)
        print(
            "large descriptors admitted", admitted, "cache bytes", cache.stat().st_size
        )
        if count < 32:
            assert admitted == count and not meta["exhausted"]
            f.stop()
    assert "metadata" in meta["exhausted"] and meta["skipped"] > 0 and meta["examples"]
    assert meta["used"] <= 16 * 1024**2 and cache.stat().st_size <= 20 * 1024**2
    big = next(i for i, row in enumerate(rows) if row["maker"] == "Test")
    timings = []
    for _ in range(9):
        t = time.monotonic()
        reply, length = request(f, "catalog-descriptor", meta["generation"], big)
        timings.append((time.monotonic() - t) * 1000)
        assert len(reply["descriptor"]["ports"]) == 2472
    print("detail bytes/median ms", length, round(statistics.median(timings), 2))
    f.edit("activate")
    pid = f.wait(lambda s: s["muted_workers"][0]["state"] == "bound")["muted_workers"][
        0
    ]["pid"]
    start = time.monotonic()
    scan(f)
    measure(f, "pressure rescan", start)
    assert f.wait()["muted_workers"][0]["pid"] == pid
    for n in range(600):
        (folder / f"extra-{n}.so").hardlink_to(folder / "0001.so")
    start = time.monotonic()
    scan(f)
    meta, _ = measure(f, "library limit", start)
    assert "libraries" in meta["exhausted"] and meta["count"] == 2048
    assert f.wait()["muted_workers"][0]["pid"] == pid
    f.stop()
    start = time.monotonic()
    f.p = f.start(
        *f.base,
        "serve-live",
        str(f.server.pid),
        hashlib.sha256(f.session.read_bytes()).hexdigest(),
    )
    meta, _ = measure(f, "library limit restart", start)
    assert f.wait()["studio"]["bindings"][processor]["path"] == str(amp)
    f.edit("activate")
    f.wait(lambda s: s["muted_workers"][0]["state"] == "bound")
    f.stop()

    # One extra class in a private multi-class library takes 2048 to 2049.
    # The last two-class library must be skipped in full.
    entries = json.loads(cache.read_bytes())
    key = hashlib.sha256((folder / "0002.so").read_bytes()).hexdigest()
    classes = entries["results"][key]["Ok"]
    classes.append(dict(classes[0], label="extra_class", uid=999999))
    cache.write_bytes(compact(entries))
    start = time.monotonic()
    f.p = f.start(
        *f.base,
        "serve-live",
        str(f.server.pid),
        hashlib.sha256(f.session.read_bytes()).hexdigest(),
    )
    meta, _ = measure(f, "descriptor limit", start)
    assert "descriptors" in meta["exhausted"] and meta["count"] == 2047
    assert f.wait()["studio"]["bindings"][processor]["path"] == str(amp)
    f.stop()
    print("PASS discovery headroom, explicit overflow and rack continuity")


with ExitStack() as stack:
    run(stack)
