# Virtual audio devices

[Owner guide](productionizing/owner.md) · [Delivery and limits](delivered/003-virtual-audio-devices.md)

An ordinary [upgrade](productionizing/owner.md#upgrade-the-existing-daily-installation-after-approval) leaves existing PipeWire devices alone. You can keep your drop-in indefinitely and use Shoal for new devices alongside it.

## Create a device

1. Enable editing and open **Devices → Virtual audio → + New virtual device**. The Hardware tab still lists physical devices.
2. Choose **Playback output** for an application bus like Chrome Audio, or **Microphone** to offer a signal to recording or voice apps.
3. Enter a display name and check the suggested PipeWire name. Choose a unique name before pressing **Create device**. That name stays fixed so saved routes can find the device.
4. Wait for **Live**. Connect both channels. For playback, send application outputs to the playback inputs and take the monitors to Master. For a microphone, feed the inputs from a rack and select the new microphone in the receiving app.

**Rename** updates the label in Shoal immediately. Other applications see it on device recreation. **Remove** shows connected peers, the current session's saved route count and available default information before confirmation. Other sessions can also reference this name. Saved routes remain and can wait for a missing device.

When you remove a connected playback output, its wires disappear first. **Removing…** remains visible under Devices while WirePlumber suspends the output, normally about five seconds. You can close the panel or GUI and keep working. `shoal status` also names pending removals. Other device changes wait until removal finishes. Ordinary routing on other devices continues.

If a connection returns, ownership changes or suspension takes longer than eight seconds, Shoal stops the removal and reports the problem under Devices. Some wires may already be disconnected. Check remaining connections before retrying **Remove**. A device with no links can be removed directly. The same checks apply when deactivating imported devices. Wait for completion before stopping the service or restoring the drop-in.

The service stores up to 64 stereo definitions in `$XDG_CONFIG_HOME/shoal/virtual-devices.json` (normally under `~/.config`). They apply across sessions. Closing the GUI or stopping Shoal leaves live devices available until PipeWire exits. Remove unwanted devices before uninstalling. On startup or PipeWire recovery, Shoal restores enabled definitions without the GUI. Use **Refresh** to check ownership or **Retry** after resolving a missing device. A name conflict or lost ownership record can prevent management until the next PipeWire restart. Shoal never takes over a device just because the name matches.

## Optional import

Open **Import from PipeWire…** to preview the user drop-in `pipewire/pipewire.conf.d/99-custom-sinks.conf` under the XDG config directory. This uses `/usr/bin/spa-json-dump` and accepts the stereo null adapters described in the [design](design/virtual-audio-devices.md). Unsupported settings, duplicate definitions or modules block import. Check the names, classes, monitor options and any conflicts. **Stage inactive devices** saves the definitions in Shoal without touching the running devices or drop-in. You can stop here or use **Forget** on inactive entries.

For this studio expect eight playback outputs and three microphones. Keep **Monitor follows playback volume** as imported initially. Chrome Audio has it on and Null Audio has it off. To make them consistent, tick it on the staged Null Audio entry before activation. It affects monitor outputs and has no bearing on which device is the desktop default. Changing the staged setting leaves the external instance untouched.

### Desktop handover only after approval

Allow an audio interruption. Save the layout, pause playback and stop calls and recordings. The desktop may select another output while the original devices are absent. Lower monitoring and keep playback paused until you check the defaults. Shoal does not write desktop defaults.

Run each command separately in one shell and stop on any error. Record the current playback and capture node names and keep the backup path.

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

After checking the staged list against the original, move the drop-in outside PipeWire’s configuration and reload the audio services.

```bash
mv -- "$file" "$backup/disabled"
systemctl --user restart pipewire.service pipewire-pulse.service wireplumber.service
```

Wait for Shoal to reconnect and the external devices to disappear. Choose **Activate staged devices…** and review the list. If a name is still occupied, check for another definition. Never remove a foreign device to force activation.

Run `shoal status` and `wpctl status -n`. Check for one instance of each device, Null Audio (`null_sink`) as playback default and the previous microphone as capture default. If necessary, use `wpctl set-default ID` separately for each changed default with its **current** numeric ID. Confirm the saved connections and levels before resuming playback. An application that started before the devices appeared may need its output reselected or stream reopened.

### Undo the handover

Pause audio again. Choose **Deactivate imported devices…**, review the impact and confirm. Check that the managed instances have disappeared. Leave the inactive definitions for later or forget them. If activation never happened, skip deactivation. With the same shell variables, verify the original, restore it only if the path is free and restart the services.

```bash
cmp -- "$backup/original" "$backup/disabled"
test ! -e "$file" && cp -pn -- "$backup/original" "$file"
cmp -- "$file" "$backup/original"
systemctl --user restart pipewire.service pipewire-pulse.service wireplumber.service
wpctl status -n
shoal status
```

Check defaults and routes again as above. Keep the backup until satisfied.
