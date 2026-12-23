# Build a microphone chain

Use a Wayland terminal at the repository root. The private studio uses synthetic tones. It never opens your microphone or plays sound. Use trusted LADSPA folders only. Plugins run with your user permissions.

```sh
cargo build --release --locked --features studio
scripts/start-fixture --plugin-studio
```

1. Under **Racks**, choose **Enable editing → + New rack**. Name it **Voice**, choose **Mono**, then **Create rack → Open rack**. No activation is needed.
2. Choose **Add processor**, search for `amp_mono`, then select **Mono Amplifier**. The new mono rack already has a mixer send. Choose **Insert & save**. Select **Gain**, enter **2**, then press **Enter**. Choose **Unmute** to see the synthetic output peak.
3. Choose **Add processor** again. Enter `~/audio/plugins/ladspa` in the folder field and click **Trust LADSPA folder**. Search for **RNNoise**, pick **Noise Suppressor for Voice (Mono)** and insert it. Save **70%** threshold, **500 ms** grace and **0 ms** retroactive grace. These controls can suppress the test tone.
4. Add another `amp_mono`. Enter **1.5** for gain and press **Enter**. Use **Undo edit** to revert a saved adjustment. Move the last gain **Up** and **Down**. Check that the two gains stay independent.

![Voice with two independent gains and the suppressor inspector](reports/M4/chain.png)

**Check recall.** Close the window. Press Enter in the terminal to reconnect, or type `restart` for a cold studio restart. Open **Voice** and check the order, settings and output. Processing edits save immediately inside the fixture. Ctrl+S saves layout.

**Keep your work.** Before `quit` or closing the terminal, type `export ~/Voice.json` at the studio prompt. Use an unused filename. Exiting deletes the private fixture. To open the exported copy later, run

```sh
scripts/start-fixture --plugin-studio --import-session ~/Voice.json
```

**Trusted folders are a local preference.** After upgrading from the original M4 build, add your RNNoise directory once if needed, then return to the chain and choose **Recover**. Future fixtures on the same profile remember that directory. The list lives in `$XDG_CONFIG_HOME/shoal/ladspa-folders.json` (normally `~/.config/shoal/ladspa-folders.json`). Imports never add trusted paths. A new profile needs its own approval.

Under **Add processor → Folders & scan notes**, choose **Forget folder** to remove a custom path. Other open studios pick up changes on rescan or restart. Standard search paths and `LADSPA_PATH` remain independent. Place the actual library in the trusted directory. Redirected folders and links to files outside it are skipped for custom paths.

[Acceptance evidence and technical procedures](reports/M4.md)
