# Shoal roadmap and backlog

[Delivered](delivered/README.md) · [Charter](../PROJECT.md#3-product-requirements) · [Public qualification and PipeWire issues](qualification.md)

## Agreed order

| Priority | Work | Charter |
| --- | --- | --- |
| Next | Measure end-to-end latency separately from buffer timing and plugin reports. Compensate parallel paths as the graph changes. | R04, R06, R10 |
| 2 | MIDI routing and restoration, followed by instrument hosting and MIDI processing with event timing and channel mapping. | R01–06 |
| 3 | Plugin test laboratory for isolated audition and measurement outside the live studio. | R05, R10, R12 |
| 4 | Asynchronous and buffered processing with explicit latency, underrun and recovery behaviour. Retain synchronous execution. | R04, R08, R10, R12 |
| 5 | External automation, OSC and MIDI surfaces with stable addresses, permissions, validation and applied-state feedback. | R14 |

## Alongside daily use

- Review [M7 VST3 and CLAP](delivered/006-vst3-clap.md) during desktop use. Track native editor compatibility, vendor presets, larger states and changed-build recovery.

- Investigate pointer and meter redraw costs under hardware acceleration. Check focus, scaling, clipboard, file dialogs and peripheral positions during ordinary use.
- Refine routing and rack workflows where confusing labels, missing glyphs, alignment or repeated steps cause friction. Track plugin compatibility and device return as encountered.
- Confirm transcription of both speakers and exclusion of unrelated playback when convenient.

## Ideas and deferred work

- Embedded editors after floating editors, optional Carla project import and VST2 if demand and licensing justify it.
- Stronger isolation, dry-run restoration and AES70/OCP evaluation where useful.

Add new ideas here until prioritised. Keep detailed proposals in [design](design/). On delivery, move the outcome and evidence to the [numbered log](delivered/README.md) and remove the item from this page.
