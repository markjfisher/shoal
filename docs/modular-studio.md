# Build Voice and reuse its parallel mix

Use a Wayland terminal in the repository with the [M5 dependencies](mixed-studio.md). This private studio uses a synthetic signal. Leave the outputs muted. You can build the whole graph without activating a session, connecting a microphone or starting a native worker.

```sh
cargo build --release --locked --features lv2
scripts/start-fixture --plugin-studio
```

1. **Create Voice.** Enable editing, choose **+ New rack**, select **Mono**, name it **Voice** and create it. Double-click its dashed card or choose **Open rack**. Choose **Graph → Enable graph editing**, then **Connect returns 1:1 to outputs**. This connects the end of the graph to the outer mixer.
2. **Make a chain.** Click the cable, choose **+ Plugin**, search for `amp_mono`, choose **Mono Amplifier** and **Insert processor**. Click the cable from the amplifier to **Mixer returns** and repeat for the LV2 mono **RNNoise** suppressor. If missing, enter the trusted bundle directory in **Plugin folder** and select **Trust LV2 folder**. In **Processors**, expand RNNoise and set Threshold to 70%. Return to **Graph**.
3. **Branch after suppression.** Select the last cable and choose **+ Gain**. Rename the gain **Body**. Click its gain value, type `2` and press Enter. Click empty canvas and add another gain called **Presence** at `0.5`. Drag RNNoise’s output to Presence, then Presence’s output to the same mixer return as Body. In **Sends**, set Body → Return to `0.75` and Presence → Return to `0.25`. Click **Sends** again.
4. **Group and reuse.** Shift-select Body and Presence. Choose **Group as rack**, name it **Blend**, leave **Include complete return sums** checked and choose **Group**. Select Blend and **Save to library**. Try **Expand**, **Open rack** and **Back**. The mix and its two weights are inside Blend.

![Expanded Blend with its weighted branches](reports/M6/expanded.png)

5. **Try independent copies.** Click empty canvas and choose **Insert rack** under Blend in the rack library. Patch this copy from RNNoise to the return too. Open the second Blend, change Body to `3`, then check that the original still reads `2`. Both branches now contribute to the sum. Use **Save positions** if you moved cards and want to keep their arrangement.

**Reopen.** Processing edits save immediately inside the disposable session. Close the window. At the fixture prompt use a new filename.

```text
export ~/Voice-modular.json
quit
```

At the shell run

```sh
scripts/start-fixture --plugin-studio --import-session ~/Voice-modular.json
```

Open Voice and check both Blend gains. The export contains both copies. Replacing the library entry only affects future inserts. The export grants no trust to plugin folders.

[Acceptance evidence and technical reproduction](reports/M6.md)
