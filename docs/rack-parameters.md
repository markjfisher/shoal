# Edit mixer targets · M3 D3b owner walkthrough

Start in a Wayland terminal at the repository root. This uses a disposable copy of the sample studio, a private PipeWire server and silence-only rack workers. **Nothing you set here can enable rack audio.**

```bash
cargo build --locked --release --features gui
scripts/build-muted-worker
scripts/start-fixture --rack-studio --import-session tests/m3/sessions/studio.json
```

## 1. Compare two windows

Press Enter in the starter terminal to open a second view. In both windows choose **Matrix** in **Racks** and **Open rack**. Inspect Main mix. The saved trim starts at −6 dB. Return to **System graph** in one window, enable editing there and choose **Review activation…** then **Activate session**. The other window stays view-only. Once the rack is bound, move its card a little and leave the layout unsaved. Double-click the header to return to the mixer.

You can also edit saved targets on a clean stopped plan before activation. Temporary adjustment needs a verified running rack. A restart hold or quarantine keeps the inspector read-only until reviewed recovery.

## 2. Try a temporary value

Select **Main mix** in the output list and **Trim**. Drag the slider or type `-11` into **Proposed** and press Enter. Check the original trim in the matrix and viewer. Only your proposal changed. Try **Set temporary**. Both windows now show −11 dB separately from the saved −6 dB. Check that safety mute is still enforced and application and levels remain unavailable.

Choose **Cancel**. Try again and wait 30 seconds, or close the adjusting window. The temporary target should disappear without a save. If you close the editor, press Enter in the terminal and enable editing again in the new window. Leave the original viewer open.

## 3. Save a processing choice

Enter `-10` and choose **Save target**. Confirm the saved value in both windows. A saved processing change takes effect in the session document immediately. **Save layout** is independent. Check the layout is still dirty if you kept the original window open.

- Select **Aux A** or **Gain 1** to change gain. Try `25` and check that saving is disabled. **Reset to default** proposes 0 dB. Save or cancel the proposal before switching parameters.
- Select **Mix 2**, choose **From Aux A** and propose `-0.75`. The signed coefficient is linear. Select the **Mix 2 → Main mix** cell and save `0`. A zero send remains selectable. A dash has no send to edit.
- On **Main mix**, inspect **Mute** and **Bypass**. Neither offers temporary adjustment. Request bypass and review **Aux B** as the dry source before saving. Dry skips gain, wet processing and trim. Output mute and enforced safety silence still take precedence.
- Return to the graph during a proposal. Try **Keep editing**, then **Discard and leave**. Neither saves. Open a fresh view from the terminal to check the last saved values.

To retain the work, export the saved document outside the fixture directory before closing the windows and entering `quit`. You can reopen the export with the same starter command using its path after `--import-session`. The fixture is deleted on exit.

[Acceptance evidence and screenshots](reports/M3-D3b.md)
