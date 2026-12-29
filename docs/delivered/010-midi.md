# 010 · MIDI routing and restoration

29 December 2026 · R01–R03 · [Design](../design/midi.md) · [Owner guide](../productionizing/owner.md#midi-routing)

The canvas and service now patch matching MIDI ports through PipeWire.
Existing session endpoints store `midi` or `ump` with a null audio channel.
Existing audio documents need no migration. Older Shoal builds that only
accept audio routes cannot open a session once it contains MIDI routes.

MIDI rules require unique matches, including application streams. A named
bridge can expose multiple physical endpoints. Its saved position remains
independent of the route. Named classless filters qualify only with MIDI
evidence on every port. MIDI and audio feedback checks follow separate paths.

## Evidence and limits

- Rust tests cover dragging both ways, stereo isolation, session round trips,
  changed identifiers, duplicate ports, protocol mismatch and feedback.
- After packaging, `python -Bu tests/owner/midi.py` uses a private server.
  A control change reached a recorder alongside a second MIDI destination
  before and after client recreation. The rack worker kept its PID. A
  paused route stayed idle and an external link survived resume, forget
  and service shutdown. PipeWire logged buffer and unknown control warnings
  during negotiation. The recorded event bytes matched on both runs.
- Desktop hardware review is pending. UMP matching was checked in the model,
  without a physical UMP device. No protocol conversion, instrument hosting,
  event processing or controller mapping is included.
