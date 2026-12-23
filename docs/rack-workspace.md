# Open a rack · M3 D3a owner review

Use a Wayland terminal at the repository root. This starts a private PipeWire graph and a disposable session. Keep the terminal open. All real rack workers enforce silence.

```bash
cargo build --locked --release --features gui
scripts/build-muted-worker
scripts/start-fixture --rack-studio
```

## 1. Try the short form

Select **Enable editing** in **Racks**, then **+ New rack**. Type **Game mix** and leave **Stereo** selected. Check the generated Left and Right names and the green FL and blue FR dots. **Create rack** saves the definition and selects it. It starts stopped with matching mixer sends, muted outputs and no external routes.

Choose **Open rack** before activation. You should see two inputs, two destinations and two unity sends on the diagonal. A dash means no send. Select an output and check the saved wet sum, trim, dry source, bypass and mute. An empty wet sum shows **Silence · unmapped**. No live levels are available.

## 2. Check that the system view survives

Use **Managed · view** in the rack header to enable editing without leaving the rack. **Managed · edit** switches the whole window back to view mode. Both the selected rack and its current tab stay open. Finish any active adjustment and close native editors before switching back.

- Click **System graph** or press Escape. **Review activation…** and **Activate session**. Choose **Centre node** if necessary. The external Stereo cable checkbox remains independent of the creation preset.
- Move the card and leave the layout unsaved. Zoom until the port rows are clear. Optionally enable stereo patching and drag **Games sink / monitor_FL** to the Left input of Game mix. Expect two confirmed links. The internal matrix keeps its two sends.
- Double-click the card header. Return via **System graph**. Verify the camera, selection, inspector, layout change and cables. Also try **Open rack** from the card's context menu. Double-clicking a port should keep you in the graph.
- Press Ctrl+S in the graph to save positions. **External ports…** inside the workspace returns to the existing guarded configuration dialog. With a bound worker, names are editable and the boundary is locked.

## 3. Try a different shape

Create another rack with **Custom** and set three inputs and two outputs. Expand **Advanced port configuration**, try repeated AUX0 channels and a blank one, reorder inputs and give them friendly labels. Switch to Mono and back to Custom before creating. Check your custom edits survived. Reducing a count asks which rows to remove. Use **Keep ports** to cancel.

From **All racks**, try **Open rack** directly on the stopped definition. Select inputs, sends and output summaries. Arrow keys move through the matrix. Home and End reach the first and last cells. Use the scrollbars for large maps. Long names are available on hover and in the inspector.

## 4. Inspect a populated mixer

Close the windows and type `quit` at the starter prompt. This deletes the temporary session. To keep a copy first, follow [D2 export instructions](rack-configuration.md#reopen).

```bash
scripts/start-fixture --rack-studio --import-session tests/m3/sessions/studio.json
```

Stay in view mode. Open **Matrix**. Select **Gain 1** and **Mix 2**. The intermediate mix takes the gain stage at −0.5 and Aux A at +0.25 in that order. Select the Main mix output to see its own saved sum. The two AUX0 ports remain independent. Try Ctrl++ to increase interface scale.

Press Enter in the terminal to open another window. You can enable editing and activate in one window while the other follows Matrix. A reviewed stop should leave the viewer on the saved plan with a stopped worker. Explicit restart should update the worker status. D3a covered inspection. Continue with [D3b parameter editing](rack-parameters.md) to try saved and temporary targets. Map editing remains deferred.

Close the windows and type `quit` when finished. [Evidence and screenshots](reports/M3-D3a.md)
