# Virtual microphone configuration and latency declarations

Accepted by owner · [PipeWire #5672](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5672) submitted. Existing native worker and virtual device configuration retained.

**The monitor options matter for propagation and gain. Neither accounted for the extra quantum.** With both options enabled, the receiver still obtained the previous block. PipeWire propagated a supplied upstream latency without adding the monitor's measured 1,024 frames. The [original investigation](D5-sinks.md) and its verdicts stand.

## Which defaults apply?

Checked the supplied `99-custom-sinks.conf` as text (SHA-256 `58804bbbf2dbef1abc40ab3b428ce658488b78f0e5ce17438d258f810d8463fa`). No desktop graph was queried. These are declarations, not a claim about effective desktop policy.

| Configuration | Class | monitor.passthrough | monitor.channel-volumes |
|---|---|---|---|
| [Original fixture](../../tests/m0/server.c), mic and Discord | Audio/Source/Virtual | omitted | omitted |
| Owner's mic, Discord mic and transcribe adapters | Audio/Source/Virtual | omitted | omitted |
| Owner's nine playback sinks | Audio/Sink | true | true except null_sink, explicitly false |
| [Native 1.6.12 example](https://github.com/PipeWire/pipewire/blob/1.6.12/src/daemon/pipewire.conf.in#L305-L316), commented out | Audio/Source/Virtual | true | omitted |
| [Pulse compatibility module-null-sink](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-protocol-pulse/modules/module-null-sink.c#L182-L202) | Audio/Sink by default | defaults true | defaults true |

All three owner microphones use the same null sink factory and FL/FR layout as the fixture. The module's defaults apply when that module creates the adapter. The owner and fixture create adapters directly. The fixture explicitly requests DSP ports, monitors and preserved positions without a session manager. The owner's file leaves port setup to the desktop environment. Playback sink settings do not automatically carry over to separate microphone objects.

## Installed-library comparison

Arch Linux PipeWire and libpipewire 1:1.6.12-1. Eight fresh private cases, one per condition, native C generator → FL input of a driving virtual microphone → FL monitor → native C receiver. One fixed 48 kHz / 1,024 graph per case. Keep the class, port setup and unity volumes constant. Explicit properties were checked on the new adapter. The generator and receiver used synthetic audio with ordinal markers, with no processing worker or plugin.

Each profile ran once with ordinary declarations and once with metadata markers. The latter advertised 37 frames of output latency at the generator and 19 frames of input latency at the receiver. These asymmetric values identify direction. The probe inserted no delay.

| Explicit options | Ordinary FL latency, both directions | Tagged output at mic input → monitor → receiver | Tagged input at monitor → mic input → generator |
|---|---|---|---|
| Neither | 0 | 37 → 0 → 0 | 19 → 0 → 0 |
| Passthrough | 0 | 37 → 37 → 37 | 19 → 0 → 0 |
| Channel volumes | 0 | 37 → 0 → 0 | 19 → 0 → 0 |
| Both | 0 | 37 → 37 → 37 | 19 → 0 → 0 |

All values are frames. Quantum and nanosecond components stayed zero. ProcessLatency was empty. The observed reverse declaration stopped at the monitor even with passthrough. This is an end-to-end observation at the sampled ports. It does not identify which layer retained or replaced the reverse value.

**All eight unshifted comparisons failed.** Each source matched 144,384 frames. Each receiver owed 140 blocks starting at block 1. The first was zero and the other 139 exactly matched the preceding source block. All 143,360 receiver samples differed from current expectations. One channel-volumes-only tagged run also had an ambiguous activation timestamp. The other seven had no timing block. No offset entered the score. This comparison covers a driving source at unity gain only. It does not measure the Pulse wrapper, other gains or application-level latency.

In 1.6.12 [port_set_latency](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c#L2992-L3039) conditionally copies a declaration to the paired port. The [aggregation path](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c#L1072-L1105) skips monitors. The [monitor copy](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c#L4063-L4094) conditionally incorporates the channel mute and volume. Enabling channel volumes can therefore change audible level. Neither setting supplies a driver-dependent cycle term in these paths.

## Other application-visible sources

The [native loopback](https://docs.pipewire.org/page_module_loopback.html) can present its playback side as an Audio/Source with a separate capture stream targeting an existing source. The [Pulse virtual source](https://docs.pipewire.org/page_pulse_module_virtual_source.html) uses [that same module](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-protocol-pulse/modules/module-virtual-source.c#L68-L98), with [passive capture and source-facing playback](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-protocol-pulse/modules/module-virtual-source.c#L160-L175). Selecting a sink monitor as master retains that monitor upstream. Capturing a source directly can avoid that specific edge.

This materially changes scheduling, buffering and policy ownership. [Capture triggers playback, which keeps the newest available capture buffer](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-loopback.c#L341-L382). [Latency updates](https://github.com/PipeWire/pipewire/blob/1.6.12/src/modules/module-loopback.c#L451-L479) incorporate process latency. Neither the APIs nor this source review establish zero additional delay, uninterrupted delivery or visibility in any particular desktop application. No loopback trial was run. Keep the existing configuration and ask upstream how clients should discover this role-dependent monitor cost.

## Evidence

[Scorecards](monitor-properties/results.json) · [Captured PCM and snapshots](monitor-properties/captures.tar.xz) · [Harness](../../tests/d5/sinks/properties.py) · [Revised issue draft](../upstream/driver-monitor-latency.md)

From the repository root, `python -B tests/d5/sinks/properties.py replay` verifies all eight archived outcomes offline. The optional `tags` argument in the private probe harness requires the MONITOR_LATENCY_TEST build shown in the draft.
