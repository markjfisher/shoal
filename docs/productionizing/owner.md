# Installed studio · desktop handover

**Current owner deployment** · [Desktop results and next steps](../reports/installed-daily.md). The corrected kit is running for everyday use. Keep Carla and qpwgraph stopped while Shoal owns the studio. See the [interrupted revision 427 recovery](../reports/installed-retirement.md) for the preceding incident. Skip first-time migration on an existing studio.

The instructions below cover initial installation and future handovers. Obtain separate approval before replacing the active build or enabling login startup. [Private results](../reports/installed.md) · [Approved scope](README.md).

[Create virtual devices or optionally import an existing PipeWire drop-in](../virtual-audio.md). This is independent of upgrading Shoal and of the first-time studio migration.

## Sessions and startup

Press **Ctrl+O** from a rack or the system graph, use **Session → Sessions**, or click the session name below the graph. Select a row to see saved routing. At narrow widths, **All sessions** returns to the list. Selection leaves audio alone.

- **Switch to…** changes the running studio in the same service. Enable editing in the window if prompted. Review both studios and any unavailable endpoints. Save or discard unsaved layout edits, or cancel to keep working. Switching may interrupt audio. An empty session can leave you with no sound.
- **New session** offers **Create and switch** or **Create only**. A successful creation remains in the library if switching fails.
- **Use at startup** changes `session.default` in `config.toml`. Switching alone leaves it unchanged. **Rename** keeps the same identity and updates startup if needed.
- **Duplicate** and **Export** use the saved revision. Press Ctrl+S first to include recent moves and named views. Import, Duplicate and **Restore previous** select independent copies without changing audio.
- Tick inactive sessions and choose **Move to Trash**. Shoal moves the files and previous saves together using `gio trash`. Restore the bundle from desktop Trash and return its contents to the sessions directory if needed. Choose another startup session before removing the current default. Sessions in use are protected.

A session owns racks, routes, positions and named views. **View → Named views** recalls a camera within the current session. The last camera saves locally. **Shoal → Preferences** saves scale, visibility, meter behaviour and external wire confirmation globally in `interface.json`. Individual card meter choices follow the session UUID. **Tools → Diagnostics** shows resolution details. **Tools → Service status and recovery** opens the live routing controls. Offline recovery and service upgrades still follow the procedures below.

## Upgrade the existing daily installation after approval

Build from the chosen Git revision with `scripts/package-studio` in the checkout. This prepares `target/studio-kit/install` and prints its payload ID without changing the installation. Compare with `readlink -f "$HOME/.local/bin/shoal"`. If the IDs match there is no upgrade to install. Ignore older named kit directories.

When ready to change versions, save any pending layout, close the GUI, pause playback and lower monitoring. Leave Carla and qpwgraph stopped. Run each command separately and stop on any error. Choose the workflow that matches how you started Shoal.

### Upgrade under systemd

Use systemd for both stop and start. Stopping the unit preserves login enablement. Run these commands from the checkout with the new kit ready.

```bash
systemctl --user stop shoal.service
shoal status
```

Confirm `shoal status` reports `Stopped` before replacing the installed version.

**One-time login upgrade**. If the installer reports an existing `graphical-session.target` link, run `systemctl --user reenable shoal.service` after daemon-reload and before starting Shoal. This moves automatic startup back to the user manager. Skip this step for a service you keep disabled.

```bash
target/studio-kit/install
systemctl --user daemon-reload
systemctl --user start shoal.service
shoal status
systemctl --user is-enabled shoal.service
```

Check that the expected studio and racks are active. If login startup was enabled before the upgrade, the last command should still print `enabled`. The installer keeps your XDG files. No migration or repeat enable step is needed. Run `shoal` to reopen the GUI whenever you like.

If multiple racks stop together after an upgrade, see [Recover stalled racks](#recover-stalled-racks).

### Upgrade a manually started studio

```bash
shoal stop
shoal status
```

Confirm the service and workers exited. The installer checks its payload and selects the new version under the existing user prefix. Keep the same XDG files. Skip migration and manual recovery.

```bash
target/studio-kit/install
shoal start
shoal status
shoal
```

Confirm the expected studio, five healthy racks unless deliberately stopped, saved layout and stereo playback. Waiting players can reconnect on launch. Check any review items individually. Session **Import** and **Export** open the desktop chooser directly through optional Zenity. Cancel the chooser to type an absolute path. **Save as** creates an independent library session and offers Export for a portable JSON file. See [file workflows](../design/ui-conventions.md#files-and-library-objects). See [reversal](#normal-operation-and-reversal) for a downgrade or [manager handover](#one-manager-at-a-time) for Carla.

## Recover stalled racks

On automatic startup, **Waiting to load plugins…** and **Loading plugins…**
are normal for large or bridged instruments. The service can be ready while
these racks finish one at a time. Check **Racks** or `shoal status` for progress.

For a single plugin timeout, lower monitoring first. Enable **Managed Edit**,
open the affected rack and choose **Restart…** beside the fault. If a
previous offline attempt also failed, choose **Recover and restart…** there
or in the rack Inspector. Review the saved routes before confirming. This
retries the live rack once and may restore sound at saved levels. There is
no need to delete files, remove the instrument or restart the service.
If it fails again, keep the rack held and check the named failure and
**Folders & scan notes** before retrying.

Run `shoal status`. A single **Callback watchdog** failure calls for checking
that rack and its plugins. If several racks stall together, check `pw-top`
for a shared driver with rising ERR counts. Press Q to quit. Shoal holds
failed racks across service restarts to keep them silent until reviewed.
Leave deliberately stopped racks alone.

On the Clarett 4Pre USB at 48 kHz, a stalled driver with 1,024-frame capture
and 256-frame playback periods recovered with a temporary quantum of 256.
This affects the entire desktop. Pause playback and lower monitoring first.
Check `pw-metadata -n settings` and only use this example when
`clock.force-quantum` is initially 0 and the device supports 256 frames.

```bash
pw-metadata -n settings 0 clock.force-quantum 256
sleep 1
pw-metadata -n settings 0 clock.force-quantum 0
```

The last command restores automatic selection. Check that errors have
stopped increasing. In Shoal, enable editing, open **Racks**, select each
affected rack and choose **Restart…**. Review the routes and confirm.
Check `shoal status` for bound racks and expected routes before raising
monitoring. If the clock stalls again, leave the affected racks held and
capture `shoal status` and `pw-top` before further changes.

## If PipeWire restarts

With the restart recovery update installed, leave Shoal running. Audio will be interrupted while the server is down. The service waits for the configured PipeWire server, verifies it again and restores eligible racks and saved routes. An attached graph shows the interruption and should return to Live automatically. Closing the GUI or pressing **R** is unnecessary.

Run `shoal status` to see which racks are rendering. Missing applications can stay waiting until they reopen. A rack can remain muted until its required device and links return. Deliberate stops, paused routes and fault holds remain in effect. Review any unconfirmed edit before retrying it. External applications are responsible for recreating their own streams and temporary connections.

If Shoal keeps waiting, check `systemctl --user status pipewire.service wireplumber.service pipewire-pulse.service` and the reason in `shoal status`. Once those services are healthy, inspect **Routes** and **Racks** for a specific missing endpoint or hold. If recovery still fails, capture the status before restarting Shoal with `systemctl --user restart shoal.service` for a systemd studio or `shoal stop` followed by `shoal start` for a manual studio. Normal stop also works while waiting. The next start revalidates the session.

## Open Shoal from the desktop

On Omarchy press **Super+Space**, type **Shoal** and press **Enter**. The standard installer adds a user-local application entry and the graph waveform icon. The launcher runs `shoal gui` without a terminal. It attaches to a running studio or opens the standalone graph when the studio is stopped. Opening and closing the window leaves the service state unchanged.

## Automatic startup at login

The standard installer publishes `shoal.service` under `$XDG_DATA_HOME/systemd/user` (normally `~/.local/share/systemd/user`). It leaves enablement unchanged. A custom `--prefix` stages the unit under that prefix's `share/systemd/user` instead. The unit follows the stable launcher across upgrades.

The user manager starts `shoal foreground` after PipeWire, WirePlumber and its default target. Shoal can run without a graphical login. Its lifetime follows the user manager. It reads the same XDG configuration as `shoal start`. Check `~/.config/shoal/config.toml` for the desired session and leave `service.restore_routes` true for automatic activation. Saved pauses and rack stops still apply. Missing application streams can arrive later. No GUI or terminal is required. Keep Carla and qpwgraph out of login startup while Shoal manages the studio.

**First handover from manual startup.** Close the GUI and pause playback. Stop the current instance before installing the new kit. Skip the install command if that kit is already installed.

```bash
shoal stop
target/studio-kit/install
systemctl --user daemon-reload
systemctl --user enable --now shoal.service
shoal status
```

To enable only for future logins, omit `--now`. For normal login startup no lingering is required. Running before login or after the last logout also requires keeping the user manager and audio services available and arranging access to any audio hardware. At the next login, check `systemctl --user is-active shoal.service` and `shoal status` before opening the GUI. Run `shoal` to attach and close the window freely.

**Headless operation.** The audio engine does not require a display. Some plugins initialise their graphics toolkit even while restoring audio settings. For sessions containing VST3 or CLAP processors, a supervised launch without `DISPLAY` allows up to four seconds for the user manager to publish a local X11 display. If none appears, Shoal continues headlessly. To skip the check and strip inherited display variables from engine startup, set `Environment=SHOAL_HEADLESS=1` under `[Service]` in a user unit override. No virtual display is started.

Test the intended plugins and patches before relying on unattended playback. A plugin that rejects its saved settings still requires recovery. The native editor handshake can supply the GUI’s display later, but plugins that initialise graphics at load time may need a service restart from a graphical login. Opening the GUI alone cannot repair a failed restore.

**Shutdown and recovery.** A desktop rack or offline helper failure still stops that instance. When the system manager confirms shutdown is already in progress, Shoal leaves the saved restart holds and offline fault list unchanged. Explicit stops and existing faults survive reboot. If the system state cannot be confirmed, normal fault protection applies. For holds saved before this fix, inspect each affected rack in Managed Edit and choose Restart or Recover as appropriate.

**While supervised**, use `systemctl --user restart shoal.service` to restart with the configured session. For a new kit, follow [Upgrade under systemd](#upgrade-under-systemd). A direct `shoal start` while the unit is stopped creates a manually managed instance. Stop it before starting the unit.

**Disable login startup** with `systemctl --user disable shoal.service` to keep audio running for now. To stop as well, including before uninstalling, use

```bash
systemctl --user disable --now shoal.service
shoal status
```

Resume manual operation with `shoal start`. For startup failures inspect `systemctl --user status shoal.service`, `journalctl --user -u shoal.service -b` and the engine log under `~/.local/state/shoal/logs/service.log`. After correcting the problem, start the unit again. For a planned PipeWire restart, stop Shoal first and start it again afterwards.

## MIDI routing

In the system graph, enable editing and choose **Add**. Drag between the
square MIDI pins of an output and an input, starting at either end. Press
**Ctrl+F** and search for the keyboard by name. Connect its right-hand
**Out** pin to a running synth application's MIDI input. Route the synth's audio outputs separately
to hear it. The MIDI wire carries all channels, even with Stereo enabled.

Leave **Remember** on to restore the wire when both ports return. Turn it
off for a one-time connection. Select a wire and press Delete to review
removal. Use **Routes** to pause, resume or forget a saved rule.

Hardware with an ALSA card number and a device name in its bridge port
labels gets its own movable MIDI card. Save its position with **Ctrl+S**.
Unidentified ports and MIDI Through remain on **Midi-Bridge**. The inspector
shows the underlying bridge. Feedback protection still applies across cards
on the same bridge.

Shoal matches bridge name and class, port name, direction and protocol.
A bridge port identifies the exposed endpoint. Two units that take turns
using the same name can be indistinguishable. For uncertain identities,
use a one-time link. If several candidates match at once, resolve the
ambiguity before restoring. UMP ports connect to other UMP ports only.
Replace applies to audio playback. Shoal blocks same-node links and
potential MIDI feedback, including returns through the same bridge.

## Playing a keyboard

1. Enable editing. In **Racks → New rack**, select **Instrument**. Name it
   **Keys**, leave Receive on **All channels** and create it.
2. Open **Keys → Graph → + Plugin**. Select **Surge XT** (VST3) and choose
   **Insert processor**. If necessary, trust the folder containing the bundle
   in the plugin browser. On an older session, enable graph editing first.
3. Check that **Output L** and **Output R** feed the mixer returns. The
   instrument receives MIDI automatically. Leave the sidechain and extra
   scene outputs free. Select the plugin for **Open native editor**.
4. Return to **System graph**. With **Add** and **Remember**, connect
   **LPK25 Out** to **Keys MIDI In**. Connect **Keys Left/Right** to
   **Master In FL/FR**. Start with a low trim and unmute **Keys**.
5. Play and release a note. Enable the rack meter to check its stereo levels.

To feed Pigments from an external audio source, open **Manage ports…**
from the rack toolbar, Inspector or System Graph rack menu. Choose **Audio
inputs → + Stereo** and **Save configuration**. Connect the source to the
rack's Left and Right inputs on the system graph. Inside the rack, wire
**Inputs** to **Sidechain L** and **Sidechain R**. The patch determines how
it uses the sidechain. Adding inputs leaves the mixer and dry paths alone.
Disconnect internal cables, external links and saved routes before removing the pair.

For an existing audio rack, enable **Manage ports… → MIDI input** and
check the instrument's output connections. All supported instruments in the
rack and its children receive the same events. Use separate racks for separate parts.

Choose **MIDI processor** or enable **MIDI input** and **MIDI Thru** on any
rack to put a channel filter or transposer between the keyboard and another
MIDI input. Set **Receive** to accept a single channel or all channels,
**Send** to preserve or remap the channel and **Transpose** to shift notes by
up to 48 semitones either way. Notes outside 0–127 are dropped. MIDI Thru
publishes the filtered input events.

## Managing rack ports

Creation templates only set starting values. Use **Manage ports…** in Managed
Edit to add mono or stereo ports, change names and channels or move rows.
In View mode you can inspect the configuration. A rack without external
endpoints stays stopped. A rack can have just MIDI, just audio or both.

Each new audio output starts muted. Review its proposed unity send from a
matching new return where capacity permits. Choose another return or **Unmapped**
to change it. Expand **Mixer returns** to manage returns independently.
Removing an output keeps its returns. Choose **Also remove return** to drop
an unused one. While editing a new pair, the return follows the output name
until you rename the return or select a different mapping. Hover over a
channel code such as FL or FR to see its meaning. Return gain applies after
processing. Meters on inputs read raw audio.

In a rack graph choose **+ Rack**, name the subrack, configure its audio
pins and choose **Create subrack**. Cancel or Escape discards the draft.
Select the subrack and choose **Manage ports…** in the Inspector, or use
**Manage subrack ports…** inside its graph. You can also right-click the
subrack or a child boundary card. Disconnect a pin on both sides before
removing it. **Apply changes** saves the name and ports together.
**Undo edit** reverses that graph edit.

Subracks inherit MIDI. Audio pins appear in the immediate parent only.
Wire them explicitly to pass audio farther. The System Graph and PipeWire
see only the outer rack's published ports.

Before saving outer rack changes, release held notes and review the affected
connections. Changing a published channel replaces the port identity. Replacement outputs start muted.
Changes to published ports or MIDI settings can restart that worker, close its
editors and end temporary or external links. Eligible saved routes reconnect.
Previously stopped racks stay stopped. Resolve pending patch recovery before
editing. For an immediate reversal, reopen **Manage ports…** and choose
**Undo last port edit instead** while the saved revision still matches.
After a failed restart check the rack fault and the restored ports before
choosing **Restart**.

Export a copy before the first schema 8 save if you need to downgrade.
New racks and independent port edits use schema 8. Other racks keep their
existing signal paths. Older builds require the pre-upgrade document.

## Rack library

Open **Tools → Rack library…** from the main menu, or use **Rack library…**
in a rack graph toolbar, Inspector or right-click menu. Move the window by
its title bar and resize from the corner. Search by name and use the up
and down arrows in the search field to inspect matching racks.

The preview shows the saved graph and named ports. Use the wheel to zoom,
middle-drag to pan and **Fit** to reset. Double-click a nested rack or
choose **Open subrack** in the list. **Back to root** returns to the saved
boundary. Previewing needs no running rack. Shoal checks plugin identities
against the connected service catalogue without loading the plugins.

To save a reusable part of a graph, select a subrack or group processors
first. Choose **Save to rack library…** and enter a library name. This
leaves the selected instance's name alone. A snapshot includes its audio
boundary, nested racks, internal connections and weights, saved layout,
processors, parameters, presets and saved native state. The outer mixer,
MIDI configuration, devices and session routes belong to the parent or
session. Use session export for the whole setup.

In a rack graph with **Managed Edit** enabled, choose **Insert copy**.
Clear any cable selection first if you want a free-standing copy. A
selected cable requests insertion on that cable, subject to the usual
wiring checks. Each copy has independent identities and settings.
Renaming, replacing or deleting a library entry only affects the library.

**Duplicate…** creates another entry. Saving or importing under an existing
name offers **Replace snapshot** and retains one previous save. **Recover
previous…** saves that version under a different name, even when the current
file is damaged or missing. Confirming **Delete…** removes both versions.
Use **Refresh** after changes in another window.

**Export…** writes a new JSON file outside the library. **Import…** opens
a preview before saving. An absolute path also works if the file chooser is
unavailable. Imported files do not grant plugin trust. If dependencies are
unavailable, check discovery and plugin versions before inserting.

## Editing mixer sends

In **Managed Edit**, open **Mixer**. Rows are sources and columns are outputs.
To send a quarter of Left 2 Return to Right, click their intersection, type
`0.25` and press **Enter**. The Inspector identifies both ends and flags
mute or bypass. Changing a send leaves those switches alone.

- Under **Outputs / Output mix**, click the switch or its **On** or **Off**
  label to change one output. **On** enables that output. **Off** dims its
  name and mix and silences it, including bypass audio. The switch saves
  immediately and leaves the rack master and other outputs alone. The same
  switches appear under **Rack outputs** in the Graph Inspector.
- **Arrow keys** move between cells. **Home** and **End** jump to the corners.
- Double-click an empty cell for unity (+1). **Delete** disconnects a send.
  A connected zero is silent and remains adjustable. A dash means no send.
- Drag a connected cell horizontally, holding **Shift** for fine changes.
  The Inspector also has a slider, numeric field, unity and removal controls.
  Running racks preview the level. Release to save once. **Escape** cancels
  typing or a drag. On a stopped rack, restart to hear the saved mix.
- Entry always uses signed linear levels from −1 to +1. Negative levels invert
  polarity. The **Linear / dB** switch changes how the matrix displays levels.
  Click either label or the switch. **Mixer help** stays at the bottom of the
  Inspector while you scroll. Choose **Hide** to give the controls more room.
- **Undo send**, **Undo trim**, **Undo matrix** or **Ctrl+Z** reverses the most recent
  confirmed mixer level or preset edit while the rack is open and the saved revision
  still matches.
- Use **Advanced output routing…** for source order and bypass routing.
  Review changes to the bypass source before saving. Enabling bypass sends
  that input or silence directly to the output, skipping processing and trim.

### Matrix presets

In **Managed Edit**, choose **Matrix presets…** above the Mixer grid.
Select a preset and check the preview. Rows are sources and columns are
outputs. A dash disconnects that send. The preview uses signed linear
coefficients even when the main grid shows dB. Nothing changes in the rack
until you apply. **Undo matrix** or **Ctrl+Z** reverses the whole change.

- For stereo, check the two source and output selectors. On a larger mixer,
  choose the exact pair on each side. **Apply to selection** replaces just
  those four cells. Other sends into those outputs still contribute.
- **Stereo (identity)** restores a selected pair to unity. **Identity mapping**
  replaces the whole mix, matching rows to columns by position and clearing
  unmatched cells. **Clear matrix** disconnects every send. Check the level
  before applying. Output gain, mute and bypass stay as configured, so dry
  audio can still pass through a bypassed output.
- **Mono** averages left and right. **Centre cancellation** sends half their
  difference to both outputs. It can reduce centred vocals and bass together.
  **Wide stereo** reduces the centre by about 6 dB. Check mono playback
  after widening or reversing one channel's polarity.
- **Mid/Side encode** sends the half sum to Mid and the half difference to
  Side. Feed those signals to **Mid/Side decode** in that order. Allow
  headroom if you process them. Applying Decode over Encode in the same
  matrix replaces the first mapping. Use two successive racks to hear both.

To keep your current mix, type a name under **My presets** and choose
**Save current**. This stores the rack's complete saved matrix, including
connected zero levels and send order. Apply a preview first if you want to
save that mix. Select a saved preset to rename or delete it. Library changes
take effect immediately and leave the rack alone.

On recall, matching IDs follow renamed and reordered ports. For another rack,
assign each saved source and output explicitly or choose **Map by position**
and review the result. Each target must be distinct within its axis. A smaller
rack needs enough ports to fit every saved row and column. If the rack changes
during review, reopen the dialog. Presets are local to the user in
`$XDG_DATA_HOME/shoal/matrix-presets.json` (normally
`~/.local/share/shoal/matrix-presets.json`). Session exports include the
applied mix, leaving the reusable library on this machine.

## Rack connections

Start a cable at either port. Shoal always routes audio from output to input. For example, dragging a mono rack input to **Voice → Out FL** makes the same single connection as dragging from **Out FL** to that input.

The Mono and Stereo templates start muted with their inputs connected to matching returns and unity sends. For mono duplication, select the same mono return on the second output. Custom starts empty. Instrument starts with MIDI and a stereo return pair feeding muted outputs.

A cable to **Mixer returns** brings the processed signal into the mixer. The output sends select which returns reach each output. If the graph reports **No mixer sends**, choose **Open Mixer** and double-click the desired return and output intersections for unity sends. Check the output level before unmuting. Existing racks keep their saved mix, including deliberately empty outputs.

Disconnecting a cable leaves the live rack available. An input without a buffer contributes silence. Effects can still produce tails. When all ports are disconnected PipeWire may stop scheduling the rack until a cable returns. An explicitly stopped or quarantined rack still requires a restart.

## Live volume and rack gain

Select an application or device node on the system graph. **Live volume** appears in the Inspector when the node reports levels or mute. Enable editing to change writable controls. Release the slider to apply a change, choose **100%** for unity, or toggle mute. Scrolling over the slider leaves the level alone. Amber indicates amplification. Shoal uses the desktop volume scale from 0 to 150% and displays the corresponding dB value. External changes appear here too. The desktop controls persistence of these levels. Shoal never restores them from the studio document.

An application can publish several playback streams with the same name.
Right-click a card and choose **Edit card alias…**, or type in **Card alias**
in its Inspector. For example, label two Chromium streams “Radio” and “Meeting”.
Search finds the alias and **Clear** restores the original title. The label
lasts only for that stream in this Shoal window. Routing rules still see
Chromium and continue to connect both streams to Chrome Audio as configured.

Each card controls its own stream. If a level change is unconfirmed, check
the current value before trying again. A level confirmation timeout leaves
Managed Edit available and Shoal never automatically repeats the write.

For virtual devices built with PipeWire’s null audio adapter, Shoal uses monitor volume and mute when ordinary channel controls do not affect the outgoing signal. The card and Inspector show that monitor setting, which can differ from a desktop mixer’s volume. Changing a source affects every consumer of its capture ports. For example, a recording rack fed by Discord Microphone follows its level. A separate source fed directly by Voice remains independent.

On writable mono and linked stereo cards such as **Chrome Audio**, drag the dB value horizontally to change the desktop volume on release. Double-click to restore **100%** (0.0 dB). Click **M** to toggle mute where supported. The card follows external volume changes. Use the Inspector for unequal, unlinked or multichannel levels.

For a stereo node with matching levels, **Link FL and FR** starts on. Uncheck it for separate sliders. Linking unequal channels leaves them unchanged until the next adjustment sets them to the same value. Multichannel devices keep individual sliders.

For any running rack with audio outputs, enable editing and drag the card’s dB value horizontally or use **Rack master** in the Inspector. The level previews while dragging and saves on release. Double-click the readout to reset the master to **0 dB**. Click **M** to mute all audio outputs, including bypassed signals. Click again to restore the previous balance. MIDI continues through either setting.

A red **M** means the rack master is muted. Amber means the master is open but every individual output is muted. Use **Mixer** to unmute the desired outputs. Mono and stereo racks also have **Output trim** in the Inspector with optional FL/FR linking. Existing sessions keep their original output trims and mutes, so the new master can read **0 dB** even if the previous card showed a different level.

For an individual output, open **Mixer**, choose the output name and drag **Trim**. A running rack previews the level as you drag. Release to save once or press **Escape** during the drag to cancel. For an exact value, enter dB and press **Enter**. **Reset to 0 dB** restores unity. Bypassed outputs skip trim.

With **Link FL and FR** checked, a trim edit sets both channels to the same level. **Undo trim** restores both original levels, even if they differed. Return gain and output mute have their own link toggles.

When simplifying a mix, pause playback and move each stereo feed off the old path before connecting it to Master. Parallel paths can double the signal. Account for gain on any bypassed buses and keep independent monitoring sends intact.

## Application destinations after the Add and Replace upgrade

- **Add** keeps the current destination. Use it for extra sends and individual channels. Existing rules continue unchanged. Turn Remember off for a temporary send. WirePlumber can persist moves, so Replace requires Remember.
- **Replace** moves the whole playback stream. In edit mode, select Replace and drag a matching channel to a stereo or mono sink. The toolbar returns to Add after the drop.
- **Make primary destination** converts an existing additional connection. If WoW plays to both Null and Games Audio, select one Games wire and choose **Make primary destination**. Alternatively select one Null wire and choose **Make Games Audio primary**. Review the outputs that stay connected, the one that will disconnect and which applications share the choice. Confirm with **Make primary**.
- A shared desktop preference applies across desktop sessions. Other default streams sharing the key can move too. A declared destination can be overridden for the selected live stream. A later launch with a fresh explicit target keeps that target.
- **Omaview** starts with its existing Add rule. To play through Desktop Audio alone, select either Desktop wire and choose **Make primary destination**, then **Make primary**. Both Desktop channels should remain audible. Seek once. A new stream may briefly show Null Audio while Desktop connects. Check that only Desktop remains and other applications keep playing. To return to both, select the Desktop wire and choose **Restore Null Audio as primary**. This restores the original pair on the selected stream and returns the saved connection to Add. If another control reconnects Null on the same stream, Shoal leaves it alone.
- The first saved replacement for a fixed output writes session schema 7. It travels with the session. An earlier build needs the pre-change session for downgrade.
- **Use system default** in the primary wire or stream inspector clears the shared preference and moves the selected stream to the current desktop default. A later desktop move takes precedence. Shoal never changes the system default. If confirmation fails, inspect the actual primary and any paused Add rules before resuming.

## Historical first installation and revision 348 migration

The archived commands below describe the completed initial handover. Do not run these for upgrades. Use your regular user, with the normal XDG environment and no test variables. Keep Carla running for the baseline. Close all Shoal writers. This kit needs Python 3.11+, PipeWire, Wayland/OpenGL, Lilv and the local plugin set. No Cargo at runtime. Keep the extracted installer and original archive.

```bash
cd ~/dev/rust/shoal
backup=$HOME/shoal-backup-348-BJTgtc5L
(cd "$backup" && sha256sum --quiet -c SHA256SUMS)
cmp target/owner/voice/local/data/shoal/sessions/studio.json "$backup/profile/data/shoal/sessions/studio.json"
cd target
echo 'eaa0d9ea18a192cb75f71a829c4e0ec870333cb48bc28e1d47efcbc110a23799  shoal-5e948485e84ed1fd.tar.gz' | sha256sum -c -
kit=$HOME/shoal-kit-5e948485e84ed1fd
mkdir -m700 "$kit" && tar -xzf shoal-5e948485e84ed1fd.tar.gz -C "$kit"
"$kit/studio-kit/install"
export PATH="$HOME/.local/bin:$PATH"
shoal migrate "$backup"
```

Stop on any failure, unexpected override, conflict or drift. Expect session 296bb101-746b-553e-bda1-ae1f07b7b125, revision 348, 41 routes, 23 positions and two bookmarks. Expect Blend in the old configuration library and its backup, with identical hashes. Check both trusted plugin directories. Neither a session nor a library document grants plugin trust. Copy the current XDG trees again first if anything changed since the backup.

```bash
shoal migrate "$backup" --apply
shoal validate
cmp "$backup/profile/data/shoal/sessions/studio.json" ~/.local/share/shoal/sessions/studio.json
shoal dry-run
shoal status
```

The dry run observes the current graph. Unbound rack endpoints are expected before startup. Migration publishes the default last. Its journal under `~/.local/state/shoal/backups/migration-*/` lists new files and the original paths for numbered archive copies. A clean retry before first use completes partial publication without replacing differing files. Keep the backup and journal. Never migrate over an edited studio.

## One manager at a time

1. Save Carla, its patchbay profile and current configuration. Confirm your usual restore scripts work. Record `wpctl status`, `pw-link -l`, defaults, volumes and mute states. Use `pw-top -b -n 60` in matched 48 kHz / 1,024 ordinary playback windows for Carla and Shoal. Compare Clarett ERR **deltas**, separating setup, active use and stop. Include the Discord settings transition on both. Record any audible change even with unchanged counters.
2. Silence monitoring and capture physically. Close audio clients. Stop Carla and qpwgraph with your scripts. Check their absence and retain the intentional external links, virtual devices, silent default and external master gain. Resolve any competing paths first. Shoal does not disable another manager.
3. Start once. This authorises immediate processing. No staged handover or timer.

```bash
shoal start
shoal status
shoal
```

Expect five bound racks, matching applied/request sequence numbers, two waiting Chromium channels until playback, no unexpected holds, duplicates, loops or faults. Inspect the actual bindings and quiet output before raising monitoring. Stop on wrong routing, unsafe output, unexpected profile changes, missing processing, dropouts or unexplained errors.

4. Test ordinary browser playback and overlapping streams. For Omaview targeting Null, enable editing and Remember, pair stereo and drag to Desktop Audio. Review **Also connect when targeting null_sink**. Seek several times. Confirm both pairs survive recreation. Leave the Chromium rule default-only. Confirm real Discord conversation with a consenting peer, no duplicate return, both wet mics, Line, mixed recording on both channels and actual transcription with separate and overlapping phrases. Recheck the view controls, live edits, saved layout, GUI closure and reconnection.
5. At trial end or on a material fault, physically silence first and close clients. Exit the GUI. Run `shoal stop`. If IPC fails use `shoal emergency-stop`. Verify `shoal status`, `pgrep -a -x shoal-engine`, `pgrep -a -x shoal-ladspa`, `pw-link -l` and `wpctl status`. Expect stopped, no studio workers or owned connections, and the original external graph. Resolve any uncertainty before restarting any manager. Restore Carla and qpwgraph manually, then verify each intended pair once, default devices, levels, playback and wet microphone. Never reset PipeWire to clean up.

### Stopping unused racks

Use **Stop** to release a rack's worker and its processing load. Its saved
routes can stay enabled. They wait while the rack is stopped, including
after restarting Shoal. Other racks such as Master can still pass audio.
Use **Restart** on the stopped rack to restore eligible connections.

If you previously paused routes as a workaround, choose **Routes → Resume**
for each connection you want back. Explicit pauses survive upgrades.

### Restart after interruption

With the transparent recovery build, use **shoal start** as usual after verifying the previous service has exited and no other manager has taken over. A matching interruption marker is reused under the session writer lock. Startup checks the document, server and fresh graph. Existing matching external links stay external. Absent applications can return later. A stopped service stays stopped until started.

- Check **Routes** for deliberate pauses, unconfirmed edits or divergence. Resume only the paths you intend to restore. Resolve duplicate or ambiguous endpoints before retrying. No need to resume a waiting application.
- **Racks** shows stopped and faulted workers. Inspect the affected rack and use Restart in edit mode when appropriate. Existing holds from earlier versions remain in force because they cannot reliably be distinguished from deliberate stops.
- A corrupt or mismatched marker or holds file needs inspection against the matching session and backup. Do not delete these files to bypass validation. The optional offline `shoal recover --apply` clears only a verified interruption marker on this build. Earlier builds including the original daily installation use blanket holds with that command.

## System graph shortcuts

On the System Graph and inside racks, use the horizontal wheel to pan left or right, the vertical wheel to zoom around the pointer, or middle-drag to pan in any direction.

Right-click empty space for **New rack…** or **New virtual device…**, even with a selection or no existing racks. In View mode choose **Enable editing** first. The **Native racks** toolbar button also opens the rack list with **+ New rack**.

New racks and virtual devices appear near the right-click, or near the centre of the visible graph when created from a panel. Shoal looks for room nearby and leaves the other cards in place. Press **Ctrl+S** to save positions.

Right-click a rack for **Open rack**, **Manage ports…**, and **Duplicate rack** where supported. A duplicate starts muted. Right-click a Shoal virtual device to rename it. Hardware and external applications cannot be removed here.

**Remove “name”…** only appears when you right-click that card directly. Other selected cards and wires are never deletion targets. Check the review for connections affected by removing the card. For a running rack, **Stop and review removal** stops audio and releases its live connections. Confirm **Remove rack** separately to delete the saved rack. Cancelling at this point leaves the rack stopped. Right-click the dashed card to restart it.

## Disconnect selected wires

In **Managed · edit**, click one wire and Shift-click the other, or drag a box across both. Select wires only. Press **Delete** or right-click and choose **Disconnect selected links**. For example, select the two World of Warcraft → Null Audio wires to leave the remembered Games Audio pair alone. PipeWire can attach Null again on the next launch.

- Deleting an external or temporary wire without a saved match changes only the live graph. Shoal does not take ownership of external links.
- Deleting a wire matching a saved route also forgets that channel's rule, including restoration for future matching streams. Other live wires remain connected. Use **Routes → Forget** to leave an external match connected while removing the rule.
- For one confirmation per selection containing external wires, choose **Shoal → Preferences → Confirm before disconnecting external connections**. This defaults off and saves across sessions in `$XDG_CONFIG_HOME/shoal/interface.json` (normally `~/.config/shoal/interface.json`). An unreadable preference prompts for confirmation.
- The service checks all selected identities before starting, then removes wires individually. If a wire changes or an operation fails, check the result for completed and unattempted removals. Layout undo does not restore routing.
- **Peripheral positions** are saved with Ctrl+S alongside named views. Move previously temporary cards into place once and save. Shoal can restore them by unique node and device details even if PipeWire renumbers them. These hints cannot authorize connections. Indistinguishable cards are placed automatically. Tools → Diagnostics lists skipped moves. **Saved** means all persistable changes are saved. Existing sessions open unchanged. Older builds with strict JSON readers cannot load the optional `placements` field once saved, so retain a compatible session copy for downgrades.

## Graph visibility

Choose **Shoal → Preferences → Graph visibility → Show video-only nodes**. Video-only nodes and their wires are hidden by default and excluded from Fit all. The setting saves immediately across sessions. It leaves audio capture visible, including the audio side of a video capture device. Showing video again restores saved positions. No PipeWire links change.

## Performance

Choose **View → Performance** from any rack or the System graph. Tap **Alt** if the menus are hidden. The System graph also has a **Performance** button. The separate window stays open as you navigate. Move or resize it with your window manager. It remembers its size until you quit. The desktop controls placement.

The chart follows the latest samples. Widen it to see more time, or select **Fit history** for the full 15 minutes. Hover to inspect the nearest timestamp in UTC and the corresponding rack table. Shoal reads Linux CPU counters once a second and averages up to five intervals. The first reading needs two samples. 100% means one logical CPU.

- **Service** measures the dedicated `shoal.service` cgroup, including the supervisor. Without that accounting, **Engine + racks** sums the routing process and the rack totals below.
- **GUI** covers this window’s process, including the panel itself. **Meter threads** is the portion spent on the dedicated passive tap threads. It excludes drawing, shared PipeWire work and rack meters that reuse existing readings. To compare the overall effect, toggle **Show enabled level meters** and allow five seconds for the average to settle.
- Racks are sorted by **Total CPU**, the sum of **Host** (the rack worker, including native processing) and **Bridged plugins** (dedicated yabridge processes launched by that worker). Shared Wine services and unassigned helpers count only towards **Service** when they belong to its systemd unit. A newly started bridge needs two samples before its CPU and the rack total are available.
- **Peak** is the longest render since the worker started. **Buffer** uses the current frame count and sample rate, which may have changed since that peak. **Late** counts renders that reached or exceeded their actual cycle budget. **Xruns** counts PipeWire recovery flags observed by that rack. Both counters cover the worker lifetime. Several racks can observe the same incident, so avoid adding their counts.

A dash means no reading is available. Grey bands separate sampling gaps or changed service and session identities. Collection continues while the window is closed. Samples stay in GUI memory for 15 minutes across navigation and session changes.

- **Pause** freezes the chart and table. A gold line marks the pause. With **Fit history** off, use the slider when there is earlier data outside the displayed range. **Resume** or reopen to follow live readings.
- Enter an optional label and click **Mark** to record the current live time, even while paused. Hover over markers to see details. Shoal also marks observed rack state changes, service or session boundaries and increases in late renders or xruns.
- **Export CSV** saves all currently retained live samples and events, including those collected during a pause. Choose a new filename. Times are Unix milliseconds and elapsed milliseconds from the GUI monitoring clock. Each rack row repeats the common sample values. Group by elapsed time before aggregating. Empty cells indicate missing readings. Event rows follow the samples. Session and rack names, identifiers and event labels are included.
- **Clear… → Clear history** discards both the live and paused histories. Quitting Shoal also clears them. Only explicit export writes the history to disk.

## Live card meters

Right-click an audio card and select **Show level meter**, or use the same checkbox in the Inspector or rack details. It works in View and Edit. Hover the segments for output peaks in dBFS. Peak markers last 650 ms by default. Enable **Shoal → Preferences → Hold peaks until cleared** to retain the highest observed level per channel through silence. Double-click a meter to clear its peaks. Only the preference is saved. Disabling the meter, pausing all meters or replacing the node clears the readings. Stereo shows left and right separately. Larger channel groups show the highest peak with individual values on hover. Red indicates a peak above 0 dBFS. The gain readout is still the configured gain.

Meters start off. Shoal saves each choice locally in `interface.json` by session and unique card identity. A card without a unique identity can be metered for its current lifetime. In **Shoal → Preferences**, clear **Show enabled level meters** to pause all meters in the window without forgetting your choices.

Rack meters use existing output readings. Other cards need an audio output or monitor port. While a selected card is running and visible at 50% zoom or above, Shoal uses temporary passive PipeWire links. Other tools may display a passive filter called `shoal.level-monitor`. It keeps peak values only and writes no audio files. Closing the GUI, leaving the system graph or hiding the meter releases the subscription. An HDMI monitor port measures the monitor signal, which may differ from the loudness at the hardware output.

## Hardware without a serial number

For PCI audio devices such as the NVIDIA AD104, choose **Add** with **Remember** enabled. Select **Stereo** for paired FL and FR ports. Drag between an output and a playback input in either direction. HDMI monitor outputs carry a copy of audio sent to that card.

Shoal prefers a device serial. Without one, it can remember a PCI audio device by its bus address, vendor and product IDs and PipeWire device name. Restoration requires a unique match with the same profile, node name, media class and ports. Moving the card to another slot can leave a route waiting. An identical replacement in the same slot may match. Older builds cannot read sessions containing the new PCI selectors.

If Shoal cannot identify the device reliably, clear **Remember** to connect once. A saved card position alone never authorizes routing.

## Normal operation and reversal

- `shoal` attaches to the running session. Each window starts in view mode. Close all windows to leave audio running. Use Routes for ownership, scope and recovery. Save layout stores positions and bookmarks. The camera is local. Committed processing and routing save independently.
- `~/.config/shoal/config.toml` selects `[session]` / `default = "studio.json"`. Relative paths containing directories resolve beside the TOML file. `[service]` / `restore_routes = false` keeps the service inactive until `shoal restore`. Status, stop and GUI follow the actual instance. `shoal status --json`, `shoal watch`, `shoal explain ROUTE` and `shoal result TOKEN` support diagnosis. Log location is `~/.local/state/shoal/logs/service.log`.
- `shoal sessions`, `shoal new NAME`, `shoal save-as NAME`, `shoal export /absolute/file.json`, `shoal import /absolute/file.json NAME`, `shoal select NAME --apply`. Export uses saved state. Review scoped imports before adding `--apply`. Validate and dry-run with `--session NAME` first. Switching with `shoal restart --session NAME --apply` interrupts audio. Keep monitoring down and use `shoal start --session PREVIOUS` after verifying stop if the new studio fails. `shoal restart` alone retains the running selection. `--config /absolute/file.toml` changes settings for this invocation only.
- Stop before changing installed versions. Preserve edited config, data and state together in a fresh private directory. For a downgrade, rebuild the desired compatible Git commit in a clean checkout and use its standard installer. To uninstall, use `target/studio-kit/install --uninstall` only after verifying its payload ID matches the installed version. Neither removes user data. For a data rollback move current Shoal directories aside, restore the matched backup's config, data and state to their respective XDG shoal directories, and restore any separately archived override entries from the journal by index. Keep incompatible newer documents separate. The original preview profile remains in the backup under profile. Carla restoration does not require a Shoal downgrade.

## Everyday controls

Select a plugin in a rack and choose **Browse parameters…** in the Inspector. Above 32 editable controls, Shoal starts with a count and an invitation to browse. Smaller plugins keep their usual controls until you pin something.

- Search **All** by original name, alias, ID, group or unit. Repeated names have an ID. Select a row to keep its editor below the list while you scroll or search. **Readings** shows read-only outputs. A dash means no current reading. Check **Offline diagnostics** for stopped racks.
- Choose **Pin** on a control or reading. Select it, type an optional alias and press Enter or **Apply**. In the Inspector or **Pinned**, drag the six-dot handle to reorder or select a row and use **Up** and **Down**. On a focused row, **P** toggles the pin and **Alt + ↑/↓** moves it. Unpinning everything restores the default presentation.
- The Inspector and expanded processor share the order. The collapsed processor shows the first pin. View allows organisation. Enable editing for sound changes. Use the usual drag or precise entry controls. Escape cancels an active adjustment first.
- Shoal saves pins locally in `$XDG_CONFIG_HOME/shoal/parameter-pins.json` (normally `~/.config/shoal/parameter-pins.json`). They follow session and processor identities through renames. Duplicate a processor or rack to copy its pins once. Session exports and reusable rack files omit them. A changed build keeps the old layout separate until the matching descriptor returns.

Drag the divider between the graph and the rack Inspector to adjust its width. Double-click the divider to restore the automatic width. The split is shared across racks until you close the GUI. Hover over clipped values to read them in full.

For a large processor, open **Processor readings** and choose **Browse … readings** for the complete list. **Identity & state** shows the installed paths, IDs, audio and MIDI summary and saved state sizes. Expand **Port details** for wiring. Hover over the selected browser parameter heading to inspect its key and stored value.

When a native program changes, **Syncing patch…** pauses Shoal parameter editing in the rack. Audio can already reflect the new patch. Wait for **Auto-save** before adjusting controls in Shoal. An unsaved warning means the change has not been confirmed. Check saved settings before reopening. Pins and aliases follow the processor across patches.

Removing the only instrument leaves its rack and existing links in place. With no instrument feeding the returns, the outputs are silent. Add a replacement and connect its outputs to the mixer returns. Existing mutes and sends still apply.

## Floating LV2 editors

In Managed edit, open a rack and select an LV2 processor in Graph or Processors. Choose **Open native editor…** in the inspector. Adjust a control and let **Saving…** clear before leaving the rack. Shoal saves accepted changes automatically. Close the plugin window or use **Close editor** in the rack. The generic controls remain available.

The kit build requires X11 development files (pkg-config `x11`). On Wayland the GUI needs XWayland for these windows. The service needs no display. See [editor support and limitations](../delivered/005-native-editors.md).

## VST3 and CLAP effects

Use the usual studio kit upgrade above. Building now needs a C++20 compiler and libstdc++ in addition to the existing X11 and json-c development files. No SDK installation is needed.

In a rack in Managed edit, choose **+ Plugin** and search by effect name or format. Check the input count. ZamComp has a main mono input and a separate sidechain. Place it unconnected, patch the main pins and leave the sidechain empty unless you need it. Select the processor and choose **Open native editor…** or use its generic controls. Allow saving to finish before leaving the rack.

- Shoal scans `~/.vst3`, `~/.clap`, matching system directories and the service's `VST3_PATH` and `CLAP_PATH`. For another directory use **Trust VST3 folder** or **Trust CLAP folder** in the browser. Only trust code you would run under your own account. Check **Folders & scan notes** for conflicts. Restore a missing or changed build to a trusted folder and rescan. Retry quarantined entries explicitly.
- The Inspector shows the plugin’s formatted values when available. For example, ZamComp can show **Attack 33.7 ms** and **Ratio 4:1**. Hover for the exact saved value. A **Differs** badge means the current reading disagrees with the saved value. Hover to compare them. Expand **Offline diagnostics** on a stopped rack or **Processor readings** on a running rack for details.
- Select a parameter in the Inspector or expand the processor in **Processors**. Drag to preview, then release to save once. For exact entry, type a value such as `5 ms`, `10:1` or `-30 dB` and press **Enter**. A number alone uses the displayed unit. Press **Escape** before release or Enter to cancel. Use **Undo edit** or **Redo edit** afterwards. Switches and choices save immediately.
- An open native editor follows these changes. Stopped racks stay silent until restarted. If the plugin cannot convert an entry, use the slider. A value marked **norm.** uses the underlying 0–1 scale.
- Running racks open the actual instance. A defective editor can interrupt its rack. A stopped rack stays stopped and opens a private copy without live meters. An X11 or XWayland display is required for native windows. Headless playback works without one.
- Session export includes stored effect state and presets. The destination machine needs matching plugin builds and any external samples or licensed resources. Preserve a compatible session before using newer formats with an older build.

See [M7 delivery notes](../delivered/006-vst3-clap.md) for compatibility boundaries.

## Rack latency and path measurement

**Auto is on for existing and new racks.** When two copies of the same signal are mixed, even a short delay on one can change the sound. Shoal delays the earlier branch at the join when it knows every contributing arrival time. A parallel mix may sound different after upgrading. An independent headphone send keeps its own timing.

Open a rack and choose **Sends**. The Latency section shows output totals, each processor’s report and each join’s incoming and added frames. The graph marks delayed cables. For example, a direct signal meeting a chain of 96 and 32 frames gets 128 frames of delay at that join. The resulting mix is 2.67 ms behind the rack input at 48 kHz. A rack input starts at zero even if it already took time to reach the rack.

- **Unknown** means a delay is missing, invalid or suspect. A reliable reported zero is usable. The [RNNoise measurements](../reports/M6.md) contradict its zero, so Shoal shows the report and leaves its effective delay unknown. The lag varied with settings.
- In edit mode expand the processor to override its algorithmic latency in frames, including zero. This tells Shoal what delay is already present. For an ambiguous control output, select it only if it reports frames. **Reset** returns to plugin reporting.
- Choose **Off** at a join to keep deliberate offsets. Applying a manual branch delay replaces Auto at that join and starts other branches at zero. Enter additional delays individually. **Mixed timing** means the contributions have different arrival times. Later joins preserve that uncertainty, including through nested racks. **Auto** clears manual choices at the join.
- Explicit choices save with the rack. Allow a live change to settle before reading its final delay. A plugin that needs reactivation can briefly fade down and back up. Check overrides again after changing presets or lookahead.

**Performance** shows processing time against the audio cycle budget. A 1,024-frame cycle at 48 kHz allows 21.33 ms for work. It does not imply that each processor delays audio by 21.33 ms.

For a separate end-to-end check, open **Performance → Measure path** in edit mode. Choose the input to inject into and the output to observe. Use a quiet, isolated route. Lower monitoring first. The test signal reaches every downstream send and may reach speakers, calls or recordings. Hardware round trips need a physical return. Avoid feeding the return back into the send.

Choose **Review path…** and check both ports. **Send test signal** sends three short bursts at about −48 dBFS. Cancel or close Performance to stop. Shoal discards captured samples and removes temporary links. It reports the measured delay, spread, correlation and clock settings, with available PipeWire buffering estimates shown separately. A weak, gated or ambiguous return may give no result. The current window covers 0–400 ms at 48 kHz. The result describes the complete selected path. Do not halve a round trip or use it directly as a plugin override.
