# Can a new driver start before existing links resume after quantum reconfiguration?

Submitted as [PipeWire #5673](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5673).

Adding one link at 48 kHz / 256 caused two existing receivers to miss the same 256 frames. Both link serials survived. **Is partial restart permitted, and can clients reliably detect the loss?**

## Owner-relayed [reply from Wim Taymans](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5673#note_3871134)

> Probably yes and probably no.

On permission for partial restart and reliable client detection respectively, both answers are tentative. Neither a guarantee of continuity nor a reliable loss notification is established. See [D5 implications](../reports/D5-targets.md).

## Worker-free reproduction

Arch Linux, installed `pipewire` and `libpipewire` `1:1.6.12-1`. Native C `pw_filter` clients on a private server, no session manager, hardware, processing worker or plugin.

1. Start with a fallback `support.node.driver` and an idle `support.null-audio-sink` adapter (`Audio/Source/Virtual`, FL/FR, DSP ports, monitor enabled). Its initial target is 1,024 frames.
2. After creating the adapter, set `clock.force-quantum` to 256 via settings metadata. Connect one generator publishing distinct ordinal blocks to two independent synchronous receivers. Verify both receive consecutive blocks.
3. After at least 24,000 source frames, add generator → adapter `input_FL`. Let PipeWire select the driver. Inspect the first cycle on the new driver. The loss preceded the later monitor and second adapter links.

**Expected.** I would expect established receivers to resume with the next published block, or a detectable discontinuity if the producer can restart ahead of them.

**Observed.** On the installed library both receivers missed zero-based block 98, the first on the new driver. Relative to generator entry, the cycle completed at +17.6 µs. The links became active again at +78.9 and +98.6 µs. Both receivers next ran one cycle later. No xrun counter increased.

A private instrumented 1.6.12 build reproduced the loss at block 97. The new driver's target changed from 1,024 to 256 at constant rate. Followers suspended and links paused. Only the driver and generator were targets for the first cycle. With `default.clock.quantum = 256` from startup and the same runtime request, both receivers stayed active and lost no blocks in one comparison. The exact timing may vary.

Does [forced quantum recalculation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/context.c#L1759-L1784) intentionally allow this ordering across [follower suspension](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/context.c#L1267-L1284), [link deactivation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L1006-L1026) and [per-link readiness](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L792-L835)?

[Reproducer](https://github.com/markjfisher/shoal/blob/072d5915f3bab3971d8af561ba99b124b73ceef4/tests/d5/sinks/run.py) · [Results](https://github.com/markjfisher/shoal/blob/072d5915f3bab3971d8af561ba99b124b73ceef4/docs/reports/D5-sinks/results.json) · [PCM and event traces](https://github.com/markjfisher/shoal/blob/072d5915f3bab3971d8af561ba99b124b73ceef4/docs/reports/D5-sinks/captures.tar.xz) · Cases `stock`, `change` and `initial`.

Use a fresh checkout of the linked revision with Python 3.12+, a C compiler, pkg-config and PipeWire headers and tools. Signal failure exits nonzero. Inspect `direct` and `witness` separately from later monitor checks.

```sh
mkdir -p target/d5/sink
cc -Wall -Werror -DSHOAL_D5_TRACE tests/d5/probe.c $(pkg-config --cflags --libs libpipewire-0.3) -o target/d5/sink/probe
python -B tests/d5/sinks/run.py stock
```
