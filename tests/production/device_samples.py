"""Check gain and mute on actual private stereo monitor and capture ports."""

import subprocess as sp, os, time, json, struct, tempfile, contextlib
from pathlib import Path

root = Path(os.environ["XDG_RUNTIME_DIR"])
assert (
    __debug__ and root.parent == Path("/tmp") and root.name.startswith("shoal-devices-")
)
assert Path(os.environ["PIPEWIRE_RUNTIME_DIR"]) == root


def run(*argv):
    return sp.check_output(argv, text=True, timeout=3)


assert 'node.name = "external"' in run("wpctl", "inspect", "@DEFAULT_AUDIO_SINK@")
ports = set(run("pw-link", "-io").splitlines())
nodes = {
    x["info"]["props"]["node.name"]: x["id"]
    for x in json.loads(run("pw-dump"))
    if x["type"].endswith(":Node")
}


def check(name, inp, out, *, remove_branch=False):
    for side in ("FL", "FR"):
        assert {f"{name}:{prefix}_{side}" for prefix in (inp, out)} <= ports
    with contextlib.ExitStack() as stack:
        source = stack.enter_context(tempfile.TemporaryFile())
        target = stack.enter_context(tempfile.TemporaryFile())
        source.write(struct.pack("ff", 0.25, -0.125) * 48000 * 8)
        source.seek(0)
        for mode, prop, io in (
            ("-p", "send", dict(stdin=source)),
            ("-r", "read", dict(stdout=target)),
        ):
            proc = sp.Popen(
                [
                    "pw-cat",
                    "--raw",
                    mode,
                    "--target",
                    "0",
                    "--rate",
                    "48000",
                    "--channels",
                    "2",
                    "--format",
                    "f32",
                    "-P",
                    f"node.name={prop}",
                    "-",
                ],
                **io,
            )
            stack.callback(proc.wait)
            stack.callback(proc.terminate)
        time.sleep(0.3)

        for side in ("FL", "FR"):
            run("pw-link", f"send:output_{side}", f"{name}:{inp}_{side}")
            run("pw-link", f"{name}:{out}_{side}", f"read:input_{side}")
        if remove_branch:
            # Same player feeding two sinks, with a downstream monitor on
            # the temporary one. Keep the external stereo path running.
            for side in ("FL", "FR"):
                run("pw-link", f"send:output_{side}", f"demo:playback_{side}")
                run("pw-link", f"demo:monitor_{side}", f"mic:input_{side}")
            time.sleep(0.3)

            def link_serials():
                return {
                    x["info"]["props"]["object.serial"]
                    for x in json.loads(run("pw-dump"))
                    if x["type"].endswith(":Link")
                    and nodes["external"]
                    in (x["info"]["output-node-id"], x["info"]["input-node-id"])
                }

            original = link_serials()
            assert len(original) == 4
            before = target.tell()
            print("ready", flush=True)
            assert input() == "removed"
            time.sleep(0.25)
            assert "demo:" not in run("pw-link", "-io")
            assert link_serials() == original
            size = target.tell() - before
            assert size > 8192
            samples = struct.iter_unpack("ff", os.pread(target.fileno(), size, before))
            assert all(pair == (0.25, -0.125) for pair in samples)
            return
        for params, expected in (
            ("{ mute: false, channelVolumes: [ 1.0, 1.0 ] }", 1),
            ("{ channelVolumes: [ 0.5, 0.5 ] }", 0.5),
            ("{ mute: true }", 0),
        ):
            before = target.tell()
            run("pw-cli", "set-param", str(nodes[name]), "Props", params)
            time.sleep(0.32)
            end = target.tell()
            assert end > before + 8192, (before, end)
            samples = list(
                struct.iter_unpack("ff", os.pread(target.fileno(), 8192, end - 8192))
            )
            print(name, expected, samples[-1])
            for left, right in samples:
                assert (
                    abs(left - 0.25 * expected) < 1e-5
                    and abs(right + 0.125 * expected) < 1e-5
                ), (left, right, expected)


check("demo", "playback", "monitor")
check("mic", "input", "capture")
check("external", "playback", "monitor", remove_branch=True)
