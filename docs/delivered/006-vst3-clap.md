# 006 · Native Linux VST3 and CLAP effects

23 December 2026 · R04–08, R10–13 · Owner accepted the integrated delivery.

[Owner guide](../productionizing/owner.md#vst3-and-clap-effects) · [Original design](../design/vst3-clap.md) · [Backlog](../roadmap.md)

## What changed

The rack browser discovers both formats in system, user and explicitly trusted folders. A disposable scanner checks native modules under the existing deadline and quarantine rules. A Linux VST3 bundle includes its resources in the fingerprint. The host matches the format, stable class or plugin ID, file fingerprint and complete signature. Restore the matching build and rescan if it disappears. Conflicts require removing the ambiguity. Two DPF CLAP files in the private sample, 3BandEQ and MVerb, actually advertised the same ID.

Main and auxiliary channels have ordered keys. Sidechains are separate pins. The graph supports manual patching. Shoal stores stable parameter IDs and values in the plugin’s normalised VST3 or native CLAP range. The current qualification examples are mono and stereo at 48 kHz with blocks through 2,048 frames. The adapters accept the rack rate and block capacity at preparation and enumerate buses dynamically. Further layouts, instruments and event routing need additional work.

**Open native editor…** uses the live instance in a running rack. A GUI relay passes messages over a local same-user channel and checks the worker PID. The worker matches processor ID and build. Its main loop owns X11, controller callbacks, timers and lifecycle. The render loop uses preallocated audio planes and parameter queues. Output parameters cross through atomic slots. No UI code runs in the coordinator or Shoal GUI. A stalled or faulty plugin can take its rack down, including faults in the native window. Supervision remains per rack. A stopped rack uses a disposable editor copy. LV2 retains its existing helper.

## Yabridge discovery

Shoal scans `~/.vst3/yabridge` through the normal user VST3 root. Keep the Linux
bundle in a scanned location. The Wine installation needs no extra trusted
folder. For `Name.vst3`, Shoal accepts a regular `Contents/x86_64-linux/Name.so`
paired with a single link at `Contents/x86_64-win/Name.vst3`. The link must
point directly to an absolute, user-owned regular file of the same name under
`drive_c/Program Files/Common Files/VST3`, including vendor subfolders.
Publicly writable targets and additional redirects are rejected.

The fingerprint includes the destination path and Windows bytes. Moving the
prefix or updating the plugin requires a rescan and review of saved instances.
The helper checks the fingerprint before loading. Validated yabridge bundles
get 15 seconds for discovery to allow Wine to start. Other probes keep the
five-second limit. Shoal automatically retries an old five-second yabridge
timeout once. For subsequent failures use **+ Plugin → Retry quarantined**.
A normal rescan reuses cached results for unchanged files.

VST3 discovery accepts up
to 8,192 reported parameters and hosts up to 4,096 after filtering mapped
MIDI controls. CLAP limits on parameter counts stay unchanged. Large VST3
banks have searchable pages of 32 controls in the inspector and expanded
processor card.

The worker keeps its private home and uses a fixed system search path and
the user data directory to locate yabridge. When loading a large VST3 bank,
the supervisor allows up to eight seconds for missing worker updates.
Acknowledgement ends this allowance early.

### Wine audio during discovery

On 29 December, a fresh Pigments scan on a private PipeWire server created
yabridge capture and playback streams requesting 256 frames at 48 kHz.
The desktop Clarett had stalled twice after fresh scans with different
capture and playback periods. A longer stop with cached discovery allowed
both streams to suspend and resume at 1,024 frames without a stall.

Shoal sets `PULSE_SERVER=unix:/dev/null` in plugin subprocesses so Wine's
device checks cannot open the usual PulseAudio streams. The rack still uses
native PipeWire and supplies plugin audio through the host. A fresh scan
under the same private conditions found Pigments without either stream.
This client setting leaves direct device access outside its scope. See [Recover stalled racks](../productionizing/owner.md#recover-stalled-racks).

## Choices reviewed before implementation

- Inspected [Effekt 0.1.0](https://docs.rs/effekt/0.1.0/effekt/) and matching core, VST3 and CLAP sources. Both adapters allocate in process calls and advertise stereo layouts. The VST3 state path covers the component alone. Those constraints conflict with the callback and controller requirements.
- [vst3 0.3.0](https://docs.rs/vst3/0.3.0/vst3/) provides COM bindings. [clack-host 0.2.0](https://docs.rs/clack-host/0.2.0/clack_host/) and matching extensions provide typed CLAP lifetimes and useful thread checks. All reviewed packages declare MIT OR Apache-2.0. They remain alternatives. Shoal uses one native host boundary for both formats to keep component, UI run loop and data-thread ownership together alongside the existing native worker. This trades Clack's static checks for explicit lifecycle and thread management.
- The build uses the official [pinned MIT header subsets](../../vendor/README.md) directly. Both notices ship in the kit. Only the helper links the native host.

## Persistence and limits

Each instance carries explicit controls over a saved state base. Parameter edits reuse the running processor. Insertion and state replacements go through a disposable preparation and fresh restore. State notifications can carry a whole control bank with the opaque state, keeping the live editor open for program changes captured by that instance. VST3 component and controller streams stay separate. Plugins without a state extension rely on their parameters.

State is inline, versioned hex with a SHA-256 integrity check. This keeps session JSON, previous revisions, presets and reusable rack copies independent of any external blob cache. Existing LV2 wire keys remain compatible. Each stream is bounded to 384 KiB. Aggregate modern instance data including presets is limited to 2 MiB per session to leave IPC headroom. The editor allows 2 MiB plus 4 KiB of framing for both launch and patch updates. Large samplers, linked external files and general vendor preset conversion are outside this delivery.

## Evidence and open boundaries

- Private copies of ZamPlugins 4.5-1 ZamComp and ZamCompX2 and DPF 1.7-3 MVerb passed discovery, processing, changed audio, retained-instance and restore checks. The worker regression also rejects a changed hash and corrupted state. Use `SHOAL_EFFECT_FIXTURES` pointing to a private folder with these three modules to run `native::effect_handover`.
- A private Xvfb display exercised the host and packaged editor relay. ZamComp's output LEDs changed with incoming audio. ZamComp and MVerb gestures returned parameter values. Their stopped editors opened and closed independently. The glBars view opened but its animation was not verified. No owner's desktop, hardware or service cutover was used.
- The session codec test covers binary controller, component and CLAP streams and a different saved preset. No claim of compatibility with every vendor's non-parameter state, custom messaging or resource files. Compatibility with additional compositors and third-party program changes remains case-specific.
- The implementation uses the current default bus layout, bounded parameter banks and X11 child views. Dynamic I/O or processing restarts can require rack recovery. Continuous preview for every gesture, vendor preset browsing and automatic compatibility migration between builds remain limited. Use generic controls if a view is unavailable.

### Editing a stopped rack

Editor Test exposed a gap in the stopped-rack rules. The service allowed saved parameter changes but rejected processor insertion, removal and rewiring. The rack window displayed that refusal for just one frame.

The studio now accepts saved processor graph edits on a held rack, including after asynchronous plugin preparation. The hold stays in place. Changes to the mixer or rack definition still require their usual checks. The rack window keeps rejected edits visible until dismissal or the next operation.

A private copy of Editor Test on a separate PipeWire server verified removing RNNoise LV2, inserting ZamComp VST3 off the cable, removing it and adding RNNoise again. The saved session validated and the rack remained stopped and held throughout. ZamComp includes a sidechain input, so use **Place off the cable instead** if a single cable is selected, then patch the main pins.

### Processor Inspector

The owner opened the ZamComp VST3 window on stopped Editor Test and verified that changing Attack updated Shoal. The owner subsequently confirmed audio through Editor Test after mapping the [mixer sends](007-rack-routing.md).

The header reserves space for save status. Saved controls use fixed-height rows with differences flagged individually. The helper queries VST3 controller strings and units or CLAP value text on the control thread. It caches text by raw value and bounds feedback to 128 parameters per rack, 64 bytes per label and 12 KiB per display report. The Inspector falls back to the underlying scale when formatting is unavailable. No display strings enter saved state. The rack rate supplies the sample rate in Hz because ZamComp reports the wrong unit for that field.


### Direct parameter editing

The Inspector and Processors share one control for LADSPA, LV2, VST3 and CLAP. Slider movement previews one parameter through the existing temporary adjustment. Release saves one change. Escape releases the preview. The native editor follows the preview and returns to the saved value on cancellation. Undo and redo send scalar edits so a parameter change can retain DSP history.

Enter submits a typed value in the displayed units. A short-lived helper loads the matching VST3 or CLAP plugin, asks it to translate the entry and checks the result against the plugin’s display text. Failed conversions leave the saved target intact. The helper runs outside the GUI and audio threads.

In a private copy of Editor Test, ZamComp stayed open through entering 5 ms for Attack, cancelling a slider drag and undoing the saved edit. The conversion check also covered 10:1 Ratio, −30 dB Threshold and rejected values. These checks used a stopped rack.
