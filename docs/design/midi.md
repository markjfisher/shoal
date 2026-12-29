# MIDI routing and restoration

This slice covers R01–R03. PipeWire carries the event stream directly between
existing ports. The service uses the existing patch and reconciliation paths.
Shoal does not read events, map channels or host instruments in this delivery.

## Acceptance

- Drag from either end in Add. A matching MIDI pair makes one link even with
  Stereo enabled. Reject mismatched protocols, audio, control and video peers,
  feedback and stale endpoints. Keep existing permission and ownership checks.
- Remember off makes a temporary link. Remember on saves direction, port name
  and protocol under a unique selector. Match a shared MIDI bridge by class
  and node name, never by transient ALSA client, card or PipeWire numbers.
- Restore a saved route once the exact endpoints return. Missing endpoints
  wait, ambiguous matches stay blocked, and an existing external link satisfies
  the route without being claimed. Respect paused rules and allow removal.
- Check an existing audio session, layout preservation, changed IDs and real
  MIDI links on a private PipeWire server. Leave the owner's studio alone.
