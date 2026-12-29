# 011 · Instrument racks and MIDI processing

29 December 2026 · R01–R06 · [Playing a keyboard](../productionizing/owner.md#playing-a-keyboard) · [MIDI routing](010-midi.md)

A new Instrument rack exposes MIDI In and stereo audio outputs. The first
MIDI-capable plugin placed in an empty instrument graph feeds the mixer
returns from its first two outputs, or duplicates a mono output. Other
outputs stay available for patching. The existing mixer, effects, worker,
plugin state and native editor paths still apply.

MIDI processor racks expose MIDI In and MIDI Out for channel filtering,
remapping and transposition. Audio racks can add a MIDI input. Each rack
stores the event port identities and settings in its optional MIDI declaration.
Audio-only sessions keep their existing representation. A build predating this
delivery cannot open sessions with these new declarations.

## Processing boundaries

- One MIDI 1.0 input bus feeds all supported plugins in the worker, including
  nested processors. The filter preserves sample offsets within the block.
  The instrument template keeps two internal mixer lanes without exposing
  silent audio input sockets. Audio link masks use port identity.
- VST3 receives notes, poly pressure and mapped controllers including pitch
  bend and channel pressure. Discovery separates virtual MIDI controllers
  from generic parameters and uses the instrument's initial control values.
  CLAP uses raw MIDI where advertised, otherwise native CLAP note events.
- The worker accepts up to 256 events per block. It requests note release
  on input loss, stream restart or overflow. Extreme bursts can lose events.
  Avoid merging multiple keyboards into one input when independent releases
  matter. Existing 48 kHz and bounded state limits apply. Some large patches
  may exceed 384 KiB per stream or the 2 MiB session budget for serialised
  modern plugins and presets. If capture fails, the editor stays open with
  an **Unsaved** warning. Choose another patch to resume automatic saving.
- MIDI processing here is built in. Plugin-generated MIDI, SysEx, clock sync,
  UMP conversion and per-plugin event cables remain outside this scope.

## Evidence

An isolated Pigments VST3 test through yabridge used a read-only bundle,
a disposable Wine overlay and private PipeWire. Discovery retained 2,471 of
4,446 parameters after MIDI filtering. The service verified saved state in a
fresh instance and inserted the instrument into a connected rack. The worker
stayed bound, produced stereo audio for a MIDI note and returned to silence
after release. This test did not exercise the Pigments native editor.

In a separate desktop test, the owner played Arturia Pigments VST3 through
yabridge in the Keys rack using an AKAI LPK25. The native editor displayed
the Synth view and accepted effect and parameter changes. Closing the editor
left the sound unchanged. Reopening it showed the edited values, and the
settings and sound survived a Shoal service restart.

The egui template test draws the forms and round-trips their rack definitions.
On a private PipeWire server, `python -Bu tests/owner/instrument.py` exercises
the GUI's service edit protocol with the installed Surge XT VST3, captures
state and checks stereo output and release from one synthetic note. The
preloaded state also played in a separate worker. Disconnecting the test
source mid-note returned the outputs to silence. An isolated Xvfb check
received the live Surge editor's ready message while the worker stayed bound.

`python -Bu tests/owner/midi_processor.py` records the transformed events
and checks channel selection, remapping and note transposition. PipeWire
logged negotiation warnings in the private fixtures. The private tests used no physical audio outputs.
CLAP instrument playback remains unverified.
