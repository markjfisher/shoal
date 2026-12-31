# Shoal

**Shoal is a visual audio and MIDI patchbay and plugin host for Linux.** Connect apps, hardware and instruments on a PipeWire graph, build effects racks and save the whole setup as a session. Close the window and the Shoal service keeps the audio running.

[Try Shoal](#try-shoal) · [User guide](docs/productionizing/owner.md) · [Documentation](docs/README.md) · [Roadmap](docs/roadmap.md)

[![Shoal’s system graph showing one MIDI keyboard connected to six instrument racks, with audio from the racks and desktop apps routed to a USB interface](docs/images/shoal_system01.png)](docs/images/shoal_system01.png)

## Why Shoal?

A microphone might need noise reduction for calls, a clean feed for recording and a separate mix for headphones. Once you have that working, you want it back the next time you log in.

Shoal brings the connections and the processing into one place. Follow a cable into a rack, adjust a plugin, then zoom back out to see where the sound goes. You can use it every day without opening a DAW.

## What could you build?

| If you… | Try this |
| --- | --- |
| Play a MIDI keyboard | [Connect a keyboard to a software instrument](docs/productionizing/owner.md#playing-a-keyboard), add effects and send the result to your speakers. |
| Stream, record or make calls | Build a voice rack with noise reduction and compression. Give your apps a [virtual microphone](docs/virtual-audio.md) and keep the original input available for recording. |
| Manage desktop audio | Route music, games and chat to separate [virtual devices](docs/virtual-audio.md). Mix what you hear independently of what goes to a recorder. |

## What's included

- **Audio and MIDI routing.** See PipeWire devices, apps and racks together. Connect individual ports or stereo pairs and follow a signal through the graph.
- **Modular racks.** Chain processors, split a signal into parallel paths or group processors into reusable subracks. Adjust [mixer sends](docs/productionizing/owner.md#editing-mixer-sends) and compensate for [latency where paths meet](docs/productionizing/owner.md#rack-latency-and-path-measurement).
- **Plugin hosting.** Load LADSPA, LV2, VST3 and CLAP plugins. Open supported native editors side by side or [pin frequently used controls](docs/productionizing/owner.md#everyday-controls) directly in Shoal.
- **Persistent sessions.** [Switch setups](docs/productionizing/owner.md#sessions-and-startup), save named views of a busy graph and choose which session to restore at login.
- **Monitoring.** Watch signal levels and [track performance over time](docs/productionizing/owner.md#performance) while you play or edit.

### Inside the Pads rack

| Instruments and effects | Mixer |
| --- | --- |
| [![Pads rack graph with three native plugin editors and the performance monitor open](docs/images/shoal_vst_rack.png)](docs/images/shoal_vst_rack.png) | [![Four-by-four mixer matrix with unity sends to the first stereo pair and quarter-level sends to the second](docs/images/shoal_mixer01.png)](docs/images/shoal_mixer01.png) |
| Tweak Pigments alongside other plugin editors while watching CPU usage. | Send the same stereo signal to two pairs of outputs at different levels. |

## Try Shoal

Shoal is in active development and used daily on Arch Linux with PipeWire and Wayland. [Broader release testing is still in progress](docs/qualification.md).

The easiest first step is to **[view your own audio graph in read-only mode](docs/walkthroughs.md#view-your-desktop-graph)**. You can explore your existing connections without installing the service.

- [Check build requirements](docs/walkthroughs.md#build-and-test) or [try patching on an isolated PipeWire server](docs/walkthroughs.md#try-shoal-with-a-private-server).
- [Read the installed studio guide](docs/productionizing/owner.md) for everyday use, startup, upgrades and recovery.
- [Explore recent deliveries](docs/delivered/README.md) and [see what's planned](docs/roadmap.md).

## License

Shoal is free software under the [GNU General Public License, version 3](LICENSE). You can use, study, modify and share it under those terms.
