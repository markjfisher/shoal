# Pigments VST3 · Discrete parameters and native state

30 December 2026 · Investigation and compatibility fix · [Phase 2](native-patch-phase2.md) · [Roadmap](../roadmap.md)

**The ten rejections have one explanation.** Each preset returns exactly 0.5 for one declared toggle. Pigments displays On and preserves the fraction when restored. Shoal previously rejected the value before fresh verification. The [compatibility fix](#compatibility-fix) preserves it in the existing control bank.

## Reproduction

An external disposable probe used Shoal's VST3 host with the installed Pigments bundle through yabridge, an isolated X server, private Wine overlay and in-memory audio at 48 kHz with 1,024-frame blocks. Selected each factory preset in the native editor, checked the captured program name and queried every ParameterInfo and controller value. An initial search for Granular selected Enchanted Rainstick. The name check caught it and the correct factory entry was selected and recaptured.

For each program the host exposed 4,446 raw IDs, 2,471 retained parameters and 2,442 editable controls. All returned values were finite and in range. Checking all 237 one-step parameters found exactly one non-endpoint per preset. The additional column counts discrepancies against a uniform step grid for other discrete controls, independently of Shoal's validation.

| Preset | ID | FX slot | Raw | Native | Other off-grid |
| --- | ---: | --- | ---: | --- | ---: |
| Gentle Bass | 1701 | A1 | 0.5 | On | 9 |
| Glass Case | 1701 | A1 | 0.5 | On | 7 |
| Glitter Effect | 1710 | A2 | 0.5 | On | 9 |
| Golem Spell | 1755 | AUX1 | 0.5 | On | 9 |
| Granular | 1719 | A3 | 0.5 | On | 9 |
| Gravity Collapse | 1701 | A1 | 0.5 | On | 6 |
| Gravity Waves | 1710 | A2 | 0.5 | On | 8 |
| Hang Piano | 1728 | B1 | 0.5 | On | 7 |
| Hang With Me | 1737 | B2 | 0.5 | On | 9 |
| Hard Growler | 1710 | A2 | 0.5 | On | 8 |

Golem Spell also returned **1** at 1719 and Gravity Collapse **1** at 1710. Both formatted as On. All remaining Distortion Auto readings were 0 / Off. Identical text cannot recover the original value.

## Where the pattern starts and ends

Each title begins with FX and a slot name. The nine blocks begin at 1700 + 9n for n from 0 through 8. Their Distortion Auto IDs in order are A1 1701, A2 1710, A3 1719, B1 1728, B2 1737, **B3 1746**, AUX1 1755, **AUX2 1764**, **AUX3 1773**. The last three highlighted switches stayed Off in these presets. The previous block ends with AUX3 Flanger BL-20 at 1693–1699. After 1780 come F1 and F2 Comb Damping and All-Pass. Extending the arithmetic progression beyond the nine slots would identify unrelated controls.

| Offset | Title suffix | stepCount | Unit | Declared default, normalised |
| ---: | --- | ---: | --- | ---: |
| 0 | Distortion Drive | 0 | dB | 0.375 |
| 1 | Distortion Auto | 1 | — | 0 |
| 2 | Filter Cutoff | 0 | Hz | 0.183887 |
| 3 | Filter Resonance | 0 | — | 0.226633 |
| 4 | Filter Mode | 6 | — | 0.333333 |
| 5 | Filter Routing | 1 | — | 0 |
| 6 | Filter On/Off | 1 | — | 0 |
| 7 | Filter Dark | 1 | — | 0 |
| 8 | Distortion Output | 0 | dB | 0.5 |

All 81 entries had flags 1 (automatable, writable). The Auto group IDs were 68 + 25n or zero on successive queries. Titles, step counts and flags were stable. Use the stable ParamID within the plugin identity. On all nine Auto entries the native formatter and plain conversion returned Off / 0 at 0 and 0.49, and On / 1 at 0.5, 0.51 and 1. The [SDK declaration](../../vendor/pluginterfaces/vst/ivsteditcontroller.h#L53) describes one step as a toggle.

The independent grid check compared each positive step count with its nearest k / stepCount, allowing 0.000001 normalised error for this analysis only. Two additional families accounted for every other discrepancy.

- FX Delay Synced, IDs 250 + 78n across the same nine slots, declared 8 steps. Four to seven per preset returned 0.4285714328289032 (approximately 3/7), formatted as 1/4.
- Harmonic 1 and 2 Spectrum B, IDs 1204 and 1256, declared 11 steps. Both returned 0.5 in all ten presets, formatted as Move.

These multi-step readings already passed the original checks. [VST3 discovery](../../src/ladspa/modern/vst.hpp#L546) marks one-step values as integer toggles. [Snapshot validation](../../src/plugins.rs#L213) requires a complete editable bank and returns the first invalid key. A stricter universal grid check would introduce further incompatibilities.

## Native restore and explicit application

Fresh headless processes restored the captured streams using the [existing VST3 restore order](../../src/ladspa/modern/vst.hpp#L555). The probe suppressed every input scalar during restoration, activated processing, rendered 12 paced blocks and queried the controller. The installed plugin exposed a combined component/controller. Observations apply to this plugin and bridge combination. A comparison against another host on Windows would be needed to assign responsibility.

| Experiment | Result |
| --- | --- |
| Both original streams, no scalars | 10/10 reproduced **all 4,446 normalised readings exactly** per preset, including the 2,442 editable values |
| Component stream alone with component-to-controller sync | 10/10 reproduced all nine Auto values |
| Reset to 0, then controller setter 0.5 | 10/10 accepted, settled at 0.5 and restored that value from a subsequent capture |
| Reset to 0, then processor queue 0.5 with host controller reflection suppressed | Process returned success in all ten. All ten read back 0 and restored 0 from the recapture |
| Set to 1, then queue 0.5 and reflect to controller after processing | 10/10 accepted, settled at 0.5 and restored 0.5 from recaptured state |

The initial unpaced probe saw stale values immediately after setter success. The controlled runs separated rendering from main-thread calls, paced blocks and allowed ten more blocks (about 210 ms) after reflection. A process return code or immediate read alone cannot certify persistence. The processor-only test measures what the controller and saved state observed. It cannot establish what the DSP did transiently.

In a separate Gentle Bass probe all nine switches accepted 0.1, 0.25, 0.49, 0.5, 0.51, 0.75 and 0.9 with matching settled readings at display precision. A deliberately constructed nine-way 0.5 capture reloaded with nine fractions. This is a useful multiple-failure fixture. It does not establish a continuous musical control.

The original component and controller bytes matched each other for all ten. Re-serialising after native restore produced identical bytes to the original in six cases, despite exact parameter agreement in all ten. Retain both streams, fingerprint the actual captured payload and compare restored semantics separately. Do not require re-serialisation to be byte stable.

## Render checks

For each preset, five independent instances received the same MIDI note (60, velocity 96) after restore. The table gives stereo RMS over 48 blocks (1.024 s). The two baseline renders show natural variation. The remaining three explicitly applied a value via processor and controller.

| Factory preset | Native 1 | Native 2 | Set 0.5 | Set 1 | Set 0 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Gentle Bass | 0.12732 | 0.12742 | 0.13140 | 0.12707 | 0.50877 |
| Glass Case | 0.08381 | 0.08371 | 0.08359 | 0.08455 | 0.11610 |
| Glitter Effect | 0.03931 | 0.03996 | 0.04248 | 0.04255 | 0.05278 |
| Golem Spell | 0.04152 | 0.03542 | 0.03412 | 0.03773 | 0.04826 |
| Granular | 0.01255 | 0.01255 | 0.01254 | 0.01255 | 0.01389 |
| Gravity Collapse | 0.07421 | 0.07436 | 0.07462 | 0.07482 | 0.07412 |
| Gravity Waves | 0.08017 | 0.08017 | 0.08017 | 0.08017 | 0.19867 |
| Hang Piano | 0.01080 | 0.01091 | 0.01380 | 0.01403 | 0.04157 |
| Hang With Me | 0.02461 | 0.02159 | 0.02516 | 0.02651 | 0.02125 |
| Hard Growler | 0.17480 | 0.17526 | 0.17527 | 0.17530 | 0.75833 |

All renders produced finite audio. Hard Growler rose roughly 12.7 dB RMS when forced Off and peaked above unity. The test outputs never reached speakers. The 0.5 and 1 readings often gave similar levels. A single note and variable synth voices cannot prove waveform identity, equivalent behaviour in other contexts or safe rounding.

## Compatibility fix

Accept finite normalised values in [0, 1] for VST3 switches, including defaults, complete banks and native gestures. Preserve the existing f32 representation and native streams. Other formats retain their previous validation. No plugin names or parameter numbers participate in the rule.

Shoal keeps an ordinary checkbox. The midpoint determines the checkbox appearance only. A click sends 0 or 1. The value column prefers matching native text, and fractional switches take priority within the existing 128-value formatting budget. Viewing a switch or editing another control leaves its value untouched.

The existing live handoff processes the scalar and reflects it to the controller. A headless volume edit exposed a delayed read on Gentle Bass. For a valid but mismatched VST3 reading, the offline helper now allows five 5 ms waits shared by the entire processor bank. It polls again without resending the control. Non-finite values still fail immediately. The existing comparison tolerance, fresh-instance checks, state integrity checks and verified startup remain in effect.

Older builds with strict toggle validation can reject sessions containing fractional switches. Keep a pre-upgrade session copy if testing a downgrade.

### Isolated verification

Selected all ten named factory presets using the native editor in a private Phase 2 service and checked the saved program name and exact 0.5 value. After closing the editor, changing Hard Growler volume retained the fraction. Switching Off and On saved 0 and 1 respectively.

The final kit verified each saved preset and the constructed nine-fraction fixture in a fresh process with editor probing disabled. Separate render runs checked controller readings and native On labels, changed volume, then switched one Auto parameter to 0 and 1 without opening the editor. All 44 checks across the 11 instances passed, including retention of the untouched switches. The graphical regression clicks switches starting at 0, 0.25, 0.5 and 1. The commercial preset captures were discarded after testing.

Owner acceptance passed at `b0e4e770`. Previously failing presets loaded, and
Granular’s FX A3 Distortion Auto (1719) supported bidirectional native and Shoal
editing with restoration after service restart. This compatibility issue is closed.
