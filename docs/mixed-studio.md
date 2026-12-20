# Voice with LADSPA gain and LV2 suppression

This private studio runs a test signal at 48 kHz. It never opens the microphone or plays sound. Leave session activation alone. From a Wayland terminal in the repository, with Lilv, LV2 headers, Serd, json-c and the LADSPA SDK installed, run

```sh
cargo build --release --locked --features lv2
scripts/start-fixture --plugin-studio
```

1. Choose **Enable editing**, **+ New rack**, **Mono**. Name it **Voice**, create it and open it.
2. **Add processor** and search for `amp_mono`. Select **LADSPA Mono Amplifier**, tick **Map 1:1 to mixer outputs** and choose **Insert & save**. This sends the processed input to the rack output. Click the Gain number, enter **2** and press Enter. **Unmute** lets the test signal reach the meter. Native audio stays silent.
3. Add another processor. If needed enter `~/audio/plugins/lv2/rnnoise_mono.lv2` in **Plugin folder** and choose **Trust LV2 folder** once. Search for **RNNoise**. Choose the **LV2** mono result, review **Upgrade session** and insert it. Set **Threshold** to **70%**, **Grace** to **500 ms** and **Retroactive** to **0 ms**. Release a slider or press Enter in a number field to save. The suppressor can silence a test tone.
4. Add another `amp_mono`, set its Gain to **1.5** and try **Up**, then **Down**. Select RNNoise. In the inspector name a preset **Speech** and choose **Save preset**. Click **Factory default** to compare, apply it, then apply **Speech** to restore your settings.

![Three processors with direct controls and the detailed inspector](reports/M5/mixed.png)

**Keep and reopen the rack.** Edits are saved to the disposable session. Close the window and type the following at the fixture prompt. Use a new filename.

```text
export ~/Voice-mixed.json
quit
```

Back at the shell, run

```sh
scripts/start-fixture --plugin-studio --import-session ~/Voice-mixed.json
```

Open Voice and expand RNNoise. Check the order, both gains and **Speech**. A quick cold restart within the same fixture also works via `restart` after closing the window.

**Already have Voice.json?** Start with the same import command using `~/Voice.json`. Check the original controls, remove the LADSPA suppressor from this working copy, insert LV2 RNNoise and move it **Up** between the amplifiers. Keep the original export for older builds. Schema 4 requires the LV2 build.

**If output is unavailable**, check **Add processor → Folders & scan notes**. Approve only directories you trust. Plugins run with your user permissions. The profile remembers LADSPA and LV2 folders separately. Importing a document grants no folder access. After restoring the matching bundle, rescan, return to the chain and choose **Recover**.

[Measurements, test commands and limitations](reports/M5.md)
