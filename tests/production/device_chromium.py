"""Private MPRIS regression for tests/production/devices chromium."""

import math
import os
from pathlib import Path
import re
import struct
import subprocess as sp
import time
import wave

root = Path.home()
assert (
    __debug__ and root.parent == Path("/tmp") and root.name.startswith("shoal-devices-")
)
assert Path(os.environ["PIPEWIRE_RUNTIME_DIR"]) == root
assert os.environ["PULSE_SERVER"] == f"unix:{root}/pulse/native"


def run(*args):
    return sp.check_output(args, text=True, timeout=3)


def playing():
    return [float(t) for t in re.findall(r'"playing ([0-9.]+)"', log.read_text())]


with wave.open(str(root / "tone.wav"), "wb") as wav:
    wav.setparams((2, 2, 48000, 0, "NONE", "NONE"))
    tone = (int(500 * math.sin(x * 0.03)) for x in range(48000))
    wav.writeframes(b"".join(struct.pack("hh", i, i) for i in tone) * 20)

html = root / "test.html"
html.write_text("""<audio autoplay src="tone.wav"></audio><script>
const player = document.querySelector("audio");
player.onpause = () => console.log("unexpected pause");
setInterval(() => {
    if (!player.paused) console.log("playing", player.currentTime);
}, 100);
</script>""")
log = root / "browser.log"
events = root / "media.log"
with log.open("w") as err, sp.Popen(
    [
        "chromium",
        "--headless",
        "--password-store=basic",
        f"--user-data-dir={root}/profile",
        "--no-first-run",
        "--disable-background-networking",
        "--disable-gpu",
        "--enable-logging=stderr",
        "--autoplay-policy=no-user-gesture-required",
        html.as_uri(),
    ],
    stderr=err,
) as browser:
    try:
        deadline = time.monotonic() + 8
        while not (playing() and "member=Seeked" in events.read_text()):
            assert (
                browser.poll() is None and time.monotonic() < deadline
            ), "No Chromium MPRIS playback"
            time.sleep(0.1)
        original = run("pactl", "list", "short", "sink-inputs").split()
        assert original
        for side in ("FL", "FR"):
            run("pw-link", f"Chromium:output_{side}", f"demo:playback_{side}")
        time.sleep(0.4)
        before = playing()[-1]
        print("ready", flush=True)
        assert input() == "removed"
        time.sleep(0.5)
        assert "member=Pause" not in events.read_text()
        assert "unexpected pause" not in log.read_text()
        assert playing()[-1] > before
        assert original == run("pactl", "list", "short", "sink-inputs").split()
        links = run("pw-link", "-l")
        assert "demo:" not in links
        for side in ("FL", "FR"):
            assert f"external:playback_{side}" in links
    finally:
        browser.terminate()
