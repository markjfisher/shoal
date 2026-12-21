# Should a driving null sink report one quantum of monitor latency?

Submitted as [PipeWire #5672](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5672).

A synchronous virtual microphone monitor delivers the previous block while driving and the current block while following. **Is this expected, and how can clients discover the change?**

## Owner-relayed [reply from Wim Taymans](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5672#note_3871123)

> I would say this is expected, yes. I guess the monitor ports need to add a cycle of latency when the node is driving.

This supports expected driving-monitor delay. The proposed addition to reported latency is tentative. No discovery guarantee or fix is established. See [D5 implications](../reports/D5-targets.md).

## Worker-free reproduction

Arch Linux, installed `pipewire` and `libpipewire` `1:1.6.12-1`. Reproduced with the installed library and a privately instrumented 1.6.12 build. No session manager, hardware, processing worker or plugin.

1. In a private graph at 48 kHz / 1,024, create a `support.null-audio-sink` adapter with `media.class = Audio/Source/Virtual`, `audio.position = [ FL FR ]`, `monitor.passthrough = true`, `monitor.channel-volumes = true` and `adapter.auto-port-config = { mode = dsp monitor = true position = preserve }`.
2. Connect a synchronous native `pw_filter` generator to `input_FL`, then `capture_FL` (`port.monitor = true`) to a native receiver. Let PipeWire select the driver. Confirm that the adapter is driving.
3. Compare numbered, distinct source blocks with the receiver from its first eligible cycle. Inspect both ports' Latency parameters and the node's ProcessLatency.

**Expected.** A measurable extra cycle should be discoverable through latency metadata or another supported API.

**Observed.** Both directions reported zero quantum, rate and nanosecond latency. ProcessLatency was empty. Neither link was flagged async or feedback. For source blocks 1–140, the receiver got silence once, then blocks 1–139 exactly. That is 21.333 ms at /1,024. An earlier /256 case with both options omitted showed 5.333 ms.

**Property control at /1,024.** The same delay occurred with neither option, either alone or both enabled. With a test generator declaring 37 frames, [passthrough](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c#L3026-L3038) changed the output latency seen at the receiver from 0 to 37 frames. It added no monitor cycle. Channel volumes were unity.

In a separate role test with both options omitted, one uninterrupted connection delivered a zero then 21 previous blocks as driver, 48 current blocks as follower, then a zero and 22 previous blocks as driver again.

[Driver scheduling](https://docs.pipewire.org/page_scheduling.html) appears consistent with this order. The driver signalled NEED_DATA at [cycle start](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L2129-L2217). Its receiver entered before the [monitor copy](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c#L4063-L4094). The follower copied first. [Latency aggregation](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c#L1072-L1096) skips monitor ports. Does the [latency model](https://docs.pipewire.org/page_latency.html) cover this synchronous path?

[Installed-library reproducer](https://github.com/markjfisher/shoal/blob/17c6b398b1f3eb8b8d75856fd7d3367b2215cea6/tests/d5/sinks/properties.py) · [Property results](https://github.com/markjfisher/shoal/blob/17c6b398b1f3eb8b8d75856fd7d3367b2215cea6/docs/reports/monitor-properties/results.json) · [PCM and snapshots](https://github.com/markjfisher/shoal/blob/17c6b398b1f3eb8b8d75856fd7d3367b2215cea6/docs/reports/monitor-properties/captures.tar.xz) · [Original role traces](https://github.com/markjfisher/shoal/blob/17c6b398b1f3eb8b8d75856fd7d3367b2215cea6/docs/reports/D5-sinks/captures.tar.xz)

From a fresh checkout of the linked revision with Python 3.12+, a C compiler, PipeWire tools and headers, and pkg-config. The harness creates a private server. A signal mismatch exits nonzero.

```sh
mkdir -p target/monitor-properties
cc -Wall -Werror -DSHOAL_D5_TRACE -DMONITOR_LATENCY_TEST tests/d5/probe.c $(pkg-config --cflags --libs libpipewire-0.3) -o target/monitor-properties/probe
python -B tests/d5/sinks/properties.py both
```
