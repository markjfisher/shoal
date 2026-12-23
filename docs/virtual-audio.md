# Virtual audio devices

[Owner guide](productionizing/owner.md) · [Delivery and limits](delivered/003-virtual-audio-devices.md)

An ordinary [upgrade](productionizing/owner.md#upgrade-the-existing-daily-installation-after-approval) leaves existing PipeWire devices alone. You can keep your drop-in indefinitely and use Shoal for new devices alongside it.

## Create a device

1. Enable editing and open **Devices → Virtual audio → + New device**. The Hardware tab still lists physical devices.
2. Choose **Playback output** for an application bus like Chrome Audio, or **Microphone** to offer a signal to recording or voice apps.
3. Enter a display name and check the suggested PipeWire name. Choose a unique name before pressing **Create device**. That name stays fixed so saved routes can find the device.
4. Wait for **Live**. Connect both channels. For playback, send application outputs to the playback inputs and take the monitors to Master. For a microphone, feed the inputs from a rack and select the new microphone in the receiving app.

The floating window can be moved and resized. Click a live device name to locate it on the graph. Hover over its name for identifiers. Use the buttons in the Actions column to manage it. **Rename** updates the label in Shoal immediately. Other applications see it on device recreation. **Remove** shows connected peers, the current session's saved route count and available default information before confirmation. Other sessions can also reference this name. Saved routes remain and can wait for a missing device.

When you remove a connected playback output, its wires disappear first. **Removing…** remains visible under Devices while WirePlumber suspends the output, normally about five seconds. You can close the window or GUI and keep working. `shoal status` also names pending removals. Other device changes wait until removal finishes. Ordinary routing on other devices continues.

If a connection returns, ownership changes or suspension takes longer than eight seconds, Shoal stops the removal and reports the problem under Devices. Some wires may already be disconnected. Check remaining connections before retrying **Remove**. A device with no links can be removed directly. The same checks apply when deactivating imported devices. Wait for completion before stopping the service or restoring the drop-in.

The service stores up to 64 stereo definitions in `$XDG_CONFIG_HOME/shoal/virtual-devices.json` (normally under `~/.config`). They apply across sessions. Closing the GUI or stopping Shoal leaves live devices available until PipeWire exits. Remove unwanted devices before uninstalling. On startup or PipeWire recovery, Shoal restores enabled definitions without the GUI. Use **Refresh** to check ownership or **Retry** after resolving a missing device. A name conflict or lost ownership record can prevent management until the next PipeWire restart. Shoal never takes over a device just because the name matches.

## Optional import

1. Enable editing and choose **Devices → Virtual audio → Import from file…**. The desktop chooser starts in `$XDG_CONFIG_HOME/pipewire/pipewire.conf.d/` (normally `~/.config/pipewire/pipewire.conf.d/`) if available. Choose a `.conf` file anywhere. If Zenity is unavailable, enter an absolute path and click **Preview**.
2. Check the path, names, types, monitor options and live matches. Hover over a label for the PipeWire name. Tick the rows to import or use **Select all** and **Select none**. Existing library names cannot be added twice. Resolve name conflicts before activation. **Choose another file…** changes the selection. **Cancel** leaves the library unchanged.
3. **Stage** shows the selected count and saves a copy of those definitions and their source path in Shoal. If the selected file changed, preview it again. You can stop here or use **Forget** on individual inactive entries.
4. Repeat for additional files. Each full path has its own group, including when two files have the same filename. In **Import history**, **Activate staged devices…** enables every inactive entry from that path, including earlier selections. **More → Deactivate imported devices…** stops the group and keeps its definitions. History lists files with retained definitions. The review lists the devices affected.

Shoal reads the selected file using `/usr/bin/spa-json-dump`. It accepts stereo FL/FR null adapters as described in the [design](design/virtual-audio-devices.md). Unsupported settings, duplicate device names or modules block import. It never changes the selected file. The live graph is used to check names and connections. Staged definitions do not track subsequent file edits.

**Standalone files** can stay in place when activating a group. Shoal checks `pw-config -N paths` during preview and again at activation for an existing file. A dotfiles checkout can include a directory named `pipewire.conf.d` without being loaded. When a configured file points to the same file through a symlink or hard link, Shoal identifies the configured path. Back up and disable that entry and reload PipeWire before activation. For a custom daemon configuration, check its load paths separately since the command uses the service environment. For either kind, matching live devices block activation. If you copied a live drop-in elsewhere, disable the original before taking over its devices.

For this studio, select `99-custom-sinks.conf` and expect eight playback outputs and three microphones. Check the **Monitor volume** column under **Virtual audio**. Chrome Audio has it on and Null Audio has it off. To make them consistent, tick **Linked** on the inactive Null Audio entry before activation. Live entries show their configured behaviour read-only. This affects monitor outputs and leaves the desktop default unchanged.

### Desktop handover only after approval

Allow an audio interruption. Save the layout, pause playback and stop calls and recordings. The desktop may select another output while the original devices are absent. Lower monitoring and keep playback paused until you check the defaults. Shoal does not write desktop defaults.

The example below uses the current studio drop-in. For another file, set `file` to the exact path shown above its group. Run each command separately in one shell and stop on any error. Record the current playback and capture node names and keep the backup path.

```bash
wpctl status -n
wpctl inspect @DEFAULT_AUDIO_SINK@
wpctl inspect @DEFAULT_AUDIO_SOURCE@
file="${XDG_CONFIG_HOME:-$HOME/.config}/pipewire/pipewire.conf.d/99-custom-sinks.conf"
backup=$(mktemp -d "$HOME/shoal-virtual-XXXXXXXX")
echo "$backup"
cp -p -- "$file" "$backup/original"
cmp -- "$file" "$backup/original"
```

If you selected only some devices, first preserve the others in a separate PipeWire configuration. Disabling the original removes every definition it supplied. Keep track of the separate file so you can avoid duplicates during reversal.

After checking the staged list against the original, move the drop-in outside PipeWire’s configuration and reload the audio services.

```bash
mv -- "$file" "$backup/disabled"
systemctl --user restart pipewire.service pipewire-pulse.service wireplumber.service
```

Wait for Shoal to reconnect and the external devices to disappear. Choose **Activate staged devices…** under that source path and review the list. If a name is still occupied, check for another definition. Never remove a foreign device to force activation.

Run `shoal status` and `wpctl status -n`. Check for one instance of each device, Null Audio (`null_sink`) as playback default and the previous microphone as capture default. If necessary, use `wpctl set-default ID` separately for each changed default with its **current** numeric ID. Confirm the saved connections and levels before resuming playback. An application that started before the devices appeared may need its output reselected or stream reopened.

### Undo the handover

Pause audio again. Choose **Import history → More → Deactivate imported devices…** under that source path, review the impact and confirm. Check that the managed instances have disappeared. Leave the inactive definitions for later or forget them. If activation never happened, skip deactivation. If you split out any unselected devices, move that separate file outside the drop-in directory before restoring the complete original. With the same shell variables, verify the original, restore it only if the path is free and restart the services.

```bash
cmp -- "$backup/original" "$backup/disabled"
test ! -e "$file" && cp -pn -- "$backup/original" "$file"
cmp -- "$file" "$backup/original"
systemctl --user restart pipewire.service pipewire-pulse.service wireplumber.service
wpctl status -n
shoal status
```

Check defaults and routes again as above. Keep the backup until satisfied.
