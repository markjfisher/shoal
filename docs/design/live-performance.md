# Playing live with Shoal

[Roadmap](../roadmap.md) · Long-term direction

A performer could prepare several instruments and live effects, play them from hardware MIDI controllers and shape the mix from a configurable control surface. A macro could move several parameters together. A scene could recall prepared routing, balances and mappings between songs while a held note or effect tail continues where supported.

## Three responsibilities

- **Audio** runs on a predictable clock with bounded work per block. Keep loading, allocation, disk and network waits outside the callback. Measure latency from input to output, including buffering, plugins and any remote hop. Track jitter, missed deadlines and worst stalls alongside averages. Align related paths without delaying independent monitors.
- **Performance controls** share stable targets and ownership across the GUI, hardware and future remote controllers. Bound queues and coalesce superseded continuous values while preserving final values and ordered events such as note releases. Distinguish command acceptance, application by the intended worker and the first changed audio sample. Confirm audible timing with signal measurements, including ramps and downstream delay.
- **Session management** prepares and validates changes, persists verified settings and handles recovery independently. A slow save, scan or unavailable editor should leave playing and unrelated controls responsive. Show pending, applied and durable state accurately. Never let a late result overwrite a newer performance choice.

## Preparing a set

Preload instruments, effects and scenes where resources allow. Check dependencies, routing, headroom and readiness before switching. Make cold loads and unsupported transitions visible. Retain a working scene on preparation failure and isolate a failed rack with safe output behaviour. Rehearse recovery under load, including controller loss, without relying on the GUI.

The [distributed studio vision](distributed-studio.md) extends this to optional remote surfaces and processing agents. Local performance should survive a missing network peer. Measure additional buffering and clock variation before relying on a remote rack on stage.

This vision adds no delivery requirements. [Stage 4](studio-capacity.md) retains its targets of under 100 ms p95 for unrelated mute and volume acknowledgement under contention and sub-second effective editing for supported live patch changes.
