# Musical timing, transport and external synchronisation

[Deferred backlog](../roadmap.md#ideas-and-deferred-work) · Unprioritised investigation · [Instrument racks](../delivered/011-instruments.md)

Shoal should let hosted instruments and effects play in time across racks, including when the GUI is closed and no DAW or external clock is present. Start with Pigments and Surge XT. Check how tempo-synchronised delays, arpeggiators, sequencers and LFOs respond to tempo, beat phase, bar position and playback state.

**Stopping musical transport must never stop ordinary audio processing, live instrument input or microphone routing.** Hosted sequencers are in scope. Shoal composition timelines, piano rolls, multitrack recording, arrangement and automation editors remain outside scope.

## Questions and possible phases

First audit what Shoal supplies today through VST3 `ProcessContext`, CLAP transport events and LV2 `time:Position` messages. Compare valid fields, units, update cadence and missing information with what each plugin actually uses. Distinguish a valid stopped position from unavailable timing.

1. **Standalone clock.** Derive musical time from the audio graph frame position and rate. Evaluate a service-owned mapping from frames to beats with a shared origin. Keep the continuous audio clock separate from the musical playhead.
2. **Controls.** Explore BPM, time signature, tap tempo and start, stop, continue and reset. Define which settings persist and how tempo or meter changes take effect at a specified frame without unintended phase jumps.
3. **Worker alignment.** Give workers a common timing snapshot and effective frame. Late or recovered workers should join the current beat. Define rebasing across PipeWire restarts, clock domains, sample-rate and quantum changes. Keep blocking calls, allocation and network traffic off the audio thread.
4. **MIDI Clock.** Evaluate input and output, Start, Continue, Stop and song position. Define source selection, jitter handling, feedback prevention and explicit behaviour on loss and reacquisition.
5. **Interoperability.** Investigate JACK and PipeWire transport capabilities and optional Ableton Link. Distinguish sharing tempo and phase from sharing transport commands. Define authority when several sources are available.
6. **Separate NSM study.** Assess New Session Manager client integration for session open, save and lifecycle, including interaction with the persistent user service. Keep session management independent of clock selection.

These are investigation stages only. They do not change delivery order.

## Licensing review

Before choosing dependencies, verify licences for the exact SDKs, libraries and bindings under consideration. Review Ableton Link’s open-source and commercial licensing paths, linking and redistribution obligations, required notices and compatibility with Shoal’s licence and distribution plans. Record the decision for each optional integration and retain a standalone build.

## Prospective acceptance tests

- With no GUI or external source, compare quarter-note repeats at 120 BPM and 90 BPM against 500 ms and approximately 667 ms. Check tap tempo, meter changes, arpeggiator steps, sequencer starts and LFO phase with suitable patches. Use format fixtures to verify timing fields independently of plugin behaviour.
- Compare beat and bar positions at the same graph frame across two racks. Start one late, restart its worker and change the quantum. Measure skew and drift against declared tolerances.
- Stop and resume transport while playing live MIDI notes, passing microphone audio and monitoring an effect tail. Verify uninterrupted routing, note-off delivery and the expected hosted sequencer behaviour.
- Exercise MIDI Clock in both directions and each supported external source separately. Test jitter, source loss, reconnection and conflicting clocks. Confirm no feedback loop or interruption to ordinary audio and verify return to standalone timing.
- If NSM is pursued, test session open, save and close independently with and without the GUI, preserving unrelated studio ownership.
