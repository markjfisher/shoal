# Should a driving null sink report one quantum of monitor latency?

A synchronous virtual microphone monitor delivers the previous block while driving and the current block while following. **Is this expected, and how can clients discover the change?**

## Worker-free reproduction

Arch Linux, installed `pipewire` and `libpipewire` `1:1.6.12-1`. Reproduced with a privately instrumented 1.6.12 build (minimal case) and the installed library (two adapters). No session manager, hardware, processing worker or plugin.

1. In a private graph at 48 kHz / 1,024, create a `support.null-audio-sink` adapter with `media.class = Audio/Source/Virtual`, `audio.position = [ FL FR ]` and `adapter.auto-port-config = { mode = dsp monitor = true position = preserve }`.
2. Connect a synchronous native `pw_filter` generator to `input_FL`, then `capture_FL` (`port.monitor = true`) to a native receiver. Let PipeWire select the driver. Confirm that the adapter is driving.
3. Compare numbered, distinct source blocks with the receiver from its first eligible cycle. Inspect both ports' Latency parameters and the node's ProcessLatency.

**Expected.** A measurable extra cycle should be discoverable through latency metadata or another supported API.

**Observed.** Both directions reported zero quantum, rate and nanosecond latency. ProcessLatency was empty. Neither link was flagged async or feedback. For source blocks 1–140, the receiver got silence once, then blocks 1–139 exactly. That is 21.333 ms at /1,024. At /256 the delay was 5.333 ms.

On one uninterrupted connection we saw a zero then 21 previous blocks as driver, 48 current blocks as follower, then a zero and 22 previous blocks as driver again.

[Driver scheduling](https://docs.pipewire.org/page_scheduling.html) appears consistent with this order. The driver signalled NEED_DATA at [cycle start](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L2129-L2217). Its receiver entered before the [monitor copy](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c#L4063-L4094). The follower copied first. [Latency aggregation](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c#L1072-L1096) skips monitor ports. Does the [latency model](https://docs.pipewire.org/page_latency.html) cover this synchronous path?

[Reproducer](https://github.com/markjfisher/shoal/blob/072d5915f3bab3971d8af561ba99b124b73ceef4/tests/d5/sinks/run.py) · [Results](https://github.com/markjfisher/shoal/blob/072d5915f3bab3971d8af561ba99b124b73ceef4/docs/reports/D5-sinks/results.json) · [PCM and event traces](https://github.com/markjfisher/shoal/blob/072d5915f3bab3971d8af561ba99b124b73ceef4/docs/reports/D5-sinks/captures.tar.xz) · Cases `minimal`, `roles`, `swap` and `stock`.

Use a fresh checkout of the linked revision with Python 3.12+, a C toolchain, PipeWire headers and tools, pkg-config, Meson and Ninja. The build checks the archive hash and installs nothing. A signal mismatch exits nonzero.

```sh
mkdir -p target/pw-lab
curl -fLsS https://codeload.github.com/PipeWire/pipewire/tar.gz/refs/tags/1.6.12 -o target/pw-lab/pw.tar.gz
bash tests/d5/sinks/build.sh
python -B tests/d5/sinks/run.py minimal
```
