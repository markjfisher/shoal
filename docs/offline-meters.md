# Try the D4 offline meters

The diagnostic build uses a disposable copy of the example studio, private PipeWire filters that always emit silence and a separate process doing arithmetic on synthetic input. **No sound is expected.** Only Matrix has diagnostic meters. The ordinary release application has no offline renderer.

From the repository root in a Wayland terminal run

```bash
cargo build --locked --features gui,service-qa
scripts/build-muted-worker --qa
scripts/start-fixture --offline-demo
```

1. Choose **Enable editing**, **Review activation…** and **Activate session**. Open **Matrix**. The amber **OFFLINE TEST** panel shows the three synthetic inputs and the two muted destinations. The native worker still has no applied values or live levels.
2. Select Main mix, choose **Mute**, clear **Request mute** and **Save target**. Look for nonzero computed output and matching offline accepted, applied and ramp-complete sequences. Select **Trim**, enter −15 and choose **Set temporary**. Compare the computed level before and after **Cancel**. Press Enter in the starter terminal for another view.
3. Try [a reviewed map change](reports/M3-D3c.md#owner-walkthrough). For example, add Aux A and Aux B to Main mix, remove Mix 2 and set the new Aux B coefficient to −1. Review both paths and save. Look for the changed sum and offline sequence. No native processing changes.
4. Type the following commands in the starter terminal, one at a time, allowing at least one window per command.

| Input | Expected result |
| --- | --- |
| `disconnected` | Only the first simulated input disconnects. Other inputs retain their tones. |
| `impulse` | Signed impulses exceed unity. Check peak, hold and OVER. |
| `silence` | Current peak and RMS return to zero. Hold and OVER remain latched. |
| `invalid` | Non-finite samples on the first input are silenced and counted. |
| `tones` | Unequal tones resume. Earlier fault counts remain visible. |
| `trip` | A simulated discontinuity produces latched faulted silence. The failed-block count increases. |

5. Request `tones` again. The fault must persist. For a fresh diagnostic generation return to **System graph**, review stopping Matrix, then explicitly restart it and reopen the mixer. This removes its private ports temporarily. Eligible private routes can return. The native helper remains safety muted throughout.
6. Close the windows and enter `quit` to remove the fixture. The session is disposable. Export a saved copy first if needed.

[Offline evidence and reproduction](reports/M3-D4.md) · [Map controls](reports/M3-D3c.md)
