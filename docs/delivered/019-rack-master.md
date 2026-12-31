# 019 · Rack master gain and mute

31 December 2026 · R03, R04, R10 · [Operating guide](../productionizing/owner.md#live-volume-and-rack-gain) · [Roadmap](../roadmap.md)

**Ready for desktop review.** The four-output Pads rack exposed a limitation in the System graph. Its meter could report peaks across all outputs, but the card controls needed a single strip or a linked FL/FR pair.

## Behaviour

Every bound, healthy live rack with audio outputs now has one master on its card and in the Inspector. Drag for a live preview, release to save, double-click for unity or click **M** to toggle master mute. The Mixer shows the master setting beside Output mix. Desktop nodes retain their existing controls.

The master scales every audio output after strip trim, dry bypass selection and individual mute, before output metering. MIDI and raw input meters are unaffected. Turning off master mute restores the previous balance, including any channels still muted in the Mixer. Red **M** indicates master mute. Amber **M** with the master open means all strips are muted.

Rack identity selects the master independently of strip order. Gain uses the existing −90 to +24 dB range, preview ownership and commit path. Both parameters use existing smoothing. The maximum plan now has 1,410 ramps. The real-time allocation and memory limits are unchanged.

Older sessions start at 0 dB with master mute off. A previous card adjustment remains on the corresponding output trims. This can change the displayed card value while preserving the sound. Neutral settings omit the optional JSON field. Older builds reject plans carrying a non-neutral master.

## Verification

- Production tests cover master selection through four outputs, independent trims and mutes, stale previews, invalid levels, ramping, inverted polarity, dry bypass, session round trips and the real-time allocation audit.
- The private PipeWire test in `tests/owner/rack_master.py` measured four peaks of 1.000, 0.501, 1.000 and 0.000. At −12 dB these became 0.251, 0.126, 0.251 and 0.000. Master mute silenced all four and survived service restart. Unmuting restored the reduced levels. The same worker handled each set of live adjustments and the output definitions stayed identical.
- Desktop check remaining · on Pads, set different output trims, mute one strip, drag the card gain and toggle **M**. Confirm the Inspector and Mixer agree and the same balance returns after restart.

## Individual output switches

Each Mixer output row now has a right-aligned **On / Off** switch. Off dims
the output name and mix. The Graph Inspector uses the same control. On means
the strip is enabled. Rack master mute can still silence it. Selecting the
output name remains a separate action for inspecting its mix.

Headless GUI tests click all four rows at two widths, checking the targeted
port, unchanged selection and disabled controls. The private audio check also
switches the fourth output on and off with master gain at −12 dB.

## Direct Mixer trim

Choose an output and drag **Trim** for live preview and one save on release.
Escape cancels a drag. Numeric entry commits on Enter. Reset and slider edits
share the matrix’s single-step undo and revision checks. Advanced output
routing stays in place during edits and feedback appears below the controls.
Bypass source review remains in effect.

The service accepts an optional second dB value on a committed stereo trim
so one undo can restore unequal starting levels atomically. This requires
a validated stereo peer, range checks and no active preview. The saved
rack format is unchanged by this follow-up.

Private graphical tests in `tests/m3/matrix.py` checked three successive
preview updates with stable widget positions and unchanged files, a single
release save, cancellation, direct entry and linked undo from equal to
unequal trims. `tests/m3/d3b.py` covered invalid input, reset, stopped
editing, previous saves and reopening in View mode.

With a unit test tone on private PipeWire, the packaged engine measured
0.501 on the selected output during a −6 dB preview while the session file
remained byte-identical. Committing −9 dB produced 0.355. Reset restored
1.000. The other three outputs and worker identity stayed unchanged.
