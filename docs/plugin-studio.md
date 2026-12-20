# Build a microphone chain

Use a Wayland terminal at the repository root. The private studio uses synthetic tones. It never opens your microphone or plays sound. Use trusted LADSPA folders only. Plugins run with your user permissions.

```sh
cargo build --release --locked --features studio
scripts/start-fixture --plugin-studio
```

1. Under **Racks**, choose **Enable editing → + New rack**. Name it **Voice**, choose **Mono**, then **Create rack → Open rack**. No activation is needed.
2. Choose **Add processor**, search for `amp_mono`, then select **Mono Amplifier**. Tick **Map 1:1 to mixer outputs** and choose **Insert & save**. Select **Gain**, enter **2**, then **Save target**. Choose **Unmute offline** to see the synthetic output peak.
3. Choose **Add processor** again. Enter `~/audio/plugins/ladspa` in the folder field and click **Add trusted folder**. Search for **RNNoise**, pick **Noise Suppressor for Voice (Mono)** and insert it. Save **70%** threshold, **500 ms** grace and **0 ms** retroactive grace. These controls can suppress the test tone.
4. Add another `amp_mono`. Try a gain of **1.5** with **Try**, then **Save temporary target**. Move the last gain **Up** and **Down**. Check that the two gains stay independent.

![Voice with two independent gains and the suppressor inspector](reports/M4/chain.png)

**Check recall.** Close the window. Press Enter in the terminal to reconnect, or type `restart` for a cold studio restart. Open **Voice** and check the order, settings and output. Processing edits save immediately inside the fixture. Ctrl+S saves layout.

**Keep your work.** Before `quit` or closing the terminal, type `export ~/Voice.json` at the studio prompt. Use an unused filename. Exiting deletes the private fixture. To open the exported copy later, run

```sh
scripts/start-fixture --plugin-studio --import-session ~/Voice.json
```

Custom folders stay local to the fixture. After import, add the trusted folder again if needed, return to the chain and choose **Recover**. The saved instances remain visible while unavailable.

[Acceptance evidence and technical procedures](reports/M4.md)
