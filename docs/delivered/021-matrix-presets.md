# 021 · Mixer matrix presets

31 December 2026 · R03, R04, R06, R10 · [Operating guide](../productionizing/owner.md#matrix-presets) · [Roadmap](../roadmap.md)

**Ready for desktop review.** Open **Mixer → Matrix presets…** in Managed Edit. The preview shows signed linear coefficients, with sources down the rows and outputs across the columns. It leaves live audio alone until Apply.

## Factory mixes

The stereo choices replace a selected two-by-two region. Here L and R denote the two selected sources. Zero entries disconnect sends.

| Preset | First output | Second output |
| --- | --- | --- |
| Stereo | L | R |
| Mono | (L + R)/2 | (L + R)/2 |
| Swap left/right | R | L |
| Narrow stereo | (3L + R)/4 | (L + 3R)/4 |
| Wide stereo | (3L − R)/4 | (3R − L)/4 |
| Centre cancellation | (L − R)/2 | (L − R)/2 |
| Mid/Side encode | (L + R)/2 | (L − R)/2 |
| Mid/Side decode | Mid + Side | Mid − Side |
| Invert both polarities | −L | −R |
| Invert left polarity | −L | R |
| Invert right polarity | L | −R |

**Identity mapping** and **Clear matrix** explicitly replace the entire matrix. Identity pairs ports by position up to the smaller dimension. Unmatched cells disconnect. Dry bypass can still pass audio. Centre cancellation affects any shared signal, including bass. Vocal reduction depends on the recording.

## Editing and reuse

- One reviewed output map carries the changed columns. A matrix flag permits simultaneous coefficient and topology changes while requiring unchanged dry sources. Ordinary routing retains its existing level restriction. Service validation, feedback checks, revision checks, publication and worker processing remain in place.
- Undo requires the confirmed next revision and matching output maps. It restores the previous sends in summation order. Return gain, output settings, plugin state and external wiring stay outside the edit.
- The GUI stores named matrices locally in `matrix-presets.json` under Shoal's XDG data directory. The file uses the existing auxiliary size bound, locking and atomic publication with a stale-write check. Sessions still store ordinary sends. No new DSP, session fields or routine IPC payloads.
- Matching IDs follow renamed and reordered ports. Missing matches need explicit assignment or **Map by position**. All saved axes must fit with distinct targets, including disconnected rows and columns. Custom presets preserve connected zero levels. Changed revisions or worker generations require a fresh preview.

## Isolated evidence

- Rust tests rendered each stereo transform against independent expected samples. Identical channels cancelled in the difference mix, opposite channels cancelled in mono, and four stereo pairs survived encode then decode. During a swap and undo, the independent monitor stayed at 0.5 for every sample of both 1,024-frame transition blocks.
- Additional tests covered a non-contiguous region, exact undo, unchanged output and gain settings, dry-source rejection, stale and invalid selections, library persistence, competing writers, reordered IDs and reuse on a different rack.
- Private Sway and PipeWire tests in `tests/m3/matrix_presets.py` exercised preview, application, undo, library actions, whole-matrix actions and a stale review. Worker identities, bindings and links remained stable. Existing matrix and advanced routing suites passed, including feedback refusal, send limits and failed publication.
- The packaged production engine in `tests/owner/mixer_sends.py` mixed two identical tone returns. Both selected outputs measured 0 for cancellation, 1 for mono and 0.75 for the saved custom mix against a unit input. A third output remained at 0.5. Links and worker PID held across edits. Restart restored the saved mix. Two of three runs, including the final kit check, logged a PipeWire buffer warning around the deliberate restart. All three passed the level and restoration checks.

For desktop acceptance, try a second output pair on Pads, undo, then save and recall across two racks. The expanded graph mixer and Stage 4 performance qualification remain pending.
