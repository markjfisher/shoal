# Surge XT VST3 restoration fidelity

30 December 2026 · [Original failure and capacity measurements](session-capacity.md) · [Roadmap](../roadmap.md)

**Desktop acceptance passed.** The owner confirmed that Init Sine and Init Square retained their correct sound after service restart, before reopening the native editor.

**The saved component was correct.** The native program changed the running sound while the separate controller still exposed scalars from the previous program. Shoal captured both and honoured the differences as edits on restore. This explains why a verified, audible patch with matching controls could still play the wrong waveform.

## Which code runs

The installed Arch package `surge-xt-vst3 1.3.4-7` records the same PKGBUILD SHA-256 as the [Arch recipe](https://gitlab.archlinux.org/archlinux/packaging/packages/surge-xt/-/blob/1.3.4-7/PKGBUILD). It selects `release_xt_1.3.4` at `f7b97c68` with JUCE `cf5754b1`.

- [setStateInformation](https://github.com/surge-synthesizer/surge/blob/f7b97c682ade0b87da85ca5968b63d5c7c98e68d/src/surge-xt/SurgeSynthProcessor.cpp#L1479-L1495) calls [enqueuePatchForLoad](https://github.com/surge-synthesizer/surge/blob/f7b97c682ade0b87da85ca5968b63d5c7c98e68d/src/common/SurgeSynthesizerIO.cpp#L379-L419), which clears queued file selections and copies the bytes. [processAudioThreadOpsWhenAudioEngineUnavailable](https://github.com/surge-synthesizer/surge/blob/f7b97c682ade0b87da85ca5968b63d5c7c98e68d/src/common/SurgeSynthesizer.cpp#L4210-L4216) runs the pending load while audio is inactive. An active engine can defer it to [processControl](https://github.com/surge-synthesizer/surge/blob/f7b97c682ade0b87da85ca5968b63d5c7c98e68d/src/common/SurgeSynthesizer.cpp#L4294). In either case processEnqueuedPatchIfNeeded loads raw data and DAW extra state.
- [1.3.4 processBlockPostFunction](https://github.com/surge-synthesizer/surge/blob/f7b97c682ade0b87da85ca5968b63d5c7c98e68d/src/surge-xt/SurgeSynthProcessor.cpp#L1039-L1058) periodically announces parameter info, program and state changes. The [later comment](https://github.com/surge-synthesizer/surge/blob/a6e80aa6b82623720f05ea863f0fa8d92679d6e7/src/surge-xt/SurgeSynthProcessor.cpp#L1140-L1148) about [#8096](https://github.com/surge-synthesizer/surge/issues/8096) concerns OSC startup after deferred deserialisation. It is absent in the packaged release.
- The [bundled VST3 wrapper](https://github.com/surge-synthesizer/JUCE/blob/cf5754b19c87ea63758802e3f4239c05a77f1412/modules/juce_audio_plugin_client/juce_audio_plugin_client_VST3.cpp#L1034-L1060) refreshes cached parameters from the processor during setComponentState, announces kParamValuesChanged and delegates the return code to the base class. The measured result was kNotImplemented despite the refresh. A [program notification](https://github.com/surge-synthesizer/JUCE/blob/cf5754b19c87ea63758802e3f4239c05a77f1412/modules/juce_audio_plugin_client/juce_audio_plugin_client_VST3.cpp#L1333-L1355) does not refresh every parameter.
- As a source reference, [JUCE's VST3 host](https://github.com/surge-synthesizer/JUCE/blob/cf5754b19c87ea63758802e3f4239c05a77f1412/modules/juce_audio_processors/format_types/juce_VST3PluginFormat.cpp#L3092-L3126) restores the component, refreshes the controller and reads back values without writing them into DSP. No second host was run.

## Fresh-process comparison

Private display, 48 kHz, 256-frame blocks. The large stream ran only in a disposable probe. Each row starts from the native component.

| Sequence | Init Square | Init Wavetable |
| --- | --- | --- |
| Component alone, no scalar replay | Square | Sine-like |
| Controller sync, no replay, activation before or after restore | Square | Sine-like |
| Stale scalar differences applied before activation and on block 0 | Saw | Saw |
| Same replay delayed until after 32 blocks | Saw | Saw |
| Refresh at capture, normal restore and edit replay | Square | Sine-like |

Before replay, Square recaptured at 52,085 bytes and Wavetable at 446,099 bytes immediately, after activation and at blocks 0 and 30. The original streams were 52,086 and 446,100 bytes. Late replay reduced them to 52,007 and 52,115. Capture-time refresh removed all 15 and 25 scalar discrepancies respectively. In a temporary copy of the host with a larger stream buffer, the fixed Wavetable capture and fresh start gave RMS 0.08286 and 0.08301 with fundamental amplitudes 0.1171 and 0.1175. This checks a deterministic sound, without claiming byte equality or coverage of arbitrary patches.

## Correction and compatibility

[Native program capture](../../src/ladspa/modern/host.cpp) now asks the [VST3 adapter](../../src/ladspa/modern/vst.hpp) to refresh a separate MIDI controller from the just-captured component before enumerating controls when there is no independent controller stream. The refresh suppresses only a reentrant value-change echo on that thread and instance. Other threads and other invalidations retain their normal checks. The running component is never reloaded. Ordinary capture, real-time processing, explicit scalar overrides, fresh verification, stream limits and live opt-in are unchanged.

**Older affected saves** can contain indistinguishable stale scalars and intentional overrides. There is no automatic rewrite. Reselect the desired native patch on the corrected build, reapply intentional edits and let verification finish.

## Regression fixture

Run the staged kit with the stock template order, private PipeWire and the isolated display wrapper in [instrument.py](../../tests/owner/instrument.py).

```sh
for wave in saw sine square; do
    SHOAL_TEST_WAVE=$wave python -B tests/owner/instrument.py --editor
    SHOAL_TEST_WAVE=$wave python -B tests/owner/instrument.py --live-patch
done
```

Median H2/H1 and H3/H1 over ten 4,096-sample Hann windows at middle C, minimum six audible windows, tolerance 0.04 against ideal ratios. All six runs passed. The live case also tests verified startup after interrupted verification, explicit recovery after worker loss and a further cold service restart. The saved volume edit is checked separately.

| Template | Before restart | Synchronous cold | Live verified startup | Explicit recovery | Live cold after recovery |
| --- | --- | --- | --- | --- | --- |
| Saw | .502 / .335 | .502 / .335 | .502 / .335 | .502 / .335 | .502 / .335 |
| Sine | .000 / .000 | .000 / .000 | .000 / .000 | .000 / .000 | .000 / .000 |
| Square | .000 / .335 | .000 / .335 | .000 / .335 | .000 / .335 | .000 / .335 |
