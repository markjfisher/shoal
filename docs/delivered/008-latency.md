# 008 · Rack compensation and path measurement

23 December 2026 · R04, R06, R10 · [Design](../design/latency.md) · [Owner guide](../productionizing/owner.md#rack-latency-and-path-measurement)

**Studio kit ready for desktop review.** No installation or desktop listening was performed during development.

## Behaviour

The worker follows LADSPA latency outputs, LV2 designation and legacy reportsLatency, VST3 latency notifications and CLAP restart and latency requests. A report belongs to one worker schedule. Zero, unknown, invalid and the observed unreliable RNNoise zero remain distinct. Users can map a frame control or override an instance.

The compiler propagates sample arrival through serial, parallel and nested processors. It aligns branches feeding cable sums, main audio inputs, mixer stages, output sums and bypass blends. A separate sidechain or external output keeps its own path. Unknown or intentionally mixed timing propagates through later joins. Auto applies to old and new sessions. Only explicit timing rules add document data.

The worker builds replacement delay lines outside the callback. It transfers unchanged history, primes new taps and crossfades over 256 frames. Required VST3 and CLAP restarts fade the affected processor over 128 frames each way, park it and reactivate it on the owner thread. Reactivation may briefly interrupt that processor or clear vendor history. Ordinary report updates keep the running instance. Each plan allows 192,000 frames per delay and 1,048,576 stored samples across the rack. A join that cannot fit receives no correction and shows a warning.

Performance separates render cost, cycle budget, PipeWire buffering estimates and measured signal travel. The confirmed mono probe uses two temporary clients on the selected server. It checks port identity, clock continuity, graph changes and repeated correlations. It never writes routing or compensation. System-wide alignment and the plugin laboratory remain separate work.

## Focused evidence

- Rust impulse tests cover a 96 + 32 frame chain, nested sums, stereo sends, dry bypass, an independent direct output, invalid and unknown reports, limits, deliberate offsets and session recall. A grouping regression caught a lost manual cable delay. The fix remaps the source across the child boundary.
- The worker publication test checks a changed report, stale schedule isolation and Rust allocation counters through a timed block. The SDK amplifier and real ZamComp, ZamCompX2 and MVerb handover checks cover parameter edits and instance reuse. Rust counters cannot observe allocations inside foreign plugins.
- [Control-port fixtures](../../tests/owner/latency-ports.py) change LADSPA and legacy LV2 reports from zero to 64 and 96 frames, then invalid. The [host check](../../tests/owner/latency-host.cpp) injects notifications into real ZamComp VST3 and MVerb CLAP hosts and checks fade, parking, latency refresh and resume. This exercises the lifecycle without claiming either effect naturally changes its latency.
- The [private PipeWire check](../../tests/owner/latency.py) recovered 333 frames at 48 kHz with a 1,024-frame quantum, zero spread and correlation 1.0. The worker reported the same delay. Late and xrun counts stayed at zero. Cancellation removed the probe clients, preserved the rack PID and left session bytes unchanged. A separate correlation test rejects a competing echo.

Desktop review remains open for the presentation of live values after reopening the GUI and audible transitions with the owner's plugins. No hardware loopback or public-release qualification is implied.
