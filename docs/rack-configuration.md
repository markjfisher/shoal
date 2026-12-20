# Create and reconnect a rack · M3 D2

D3a adds [the rack workspace](rack-workspace.md). The steps here use the current controls.

Use one Wayland terminal at the repository root. The starter runs a disposable private PipeWire server, the safety-muted manager and a patchbay. All rack setup happens in the window. Leave the terminal running.

```bash
cargo build --locked --release --features gui
scripts/build-muted-worker
scripts/start-fixture --rack-studio
```

## Create Music

1. Expect the [empty studio](reports/M3-D2/starter.png) with **Managed · view**, **Live** and **Safety mute**. The session has no racks or saved routes. The private graph already contains 22 nodes, 87 ports and 16 fixture links. If the sidebar is closed, choose **Racks**.
2. Choose **Enable editing** in this window. Select **+ New rack**, type **Music** and keep **Stereo** selected. Expand **Advanced port configuration** to change individual labels. Try naming the first input **Game left**. Leave the FL and FR channel fields intact. [Stereo example](reports/M3-D2/create1.png)
3. Choose **Create rack**. Music is saved, stopped and unconnected. Choose **Review activation…**, check what will start, then **Activate session**. Expect one new node, four new ports and no new links. A rack created later in an active session needs **Start…** in its inspector.
4. Choose **Centre node** in the Music inspector. The card represents external ports. Creating ports adds no internal signal path. All rack outputs remain silent even with confirmed cables. Processing targets belong to D3. Expanding a rack to edit an internal graph belongs to R06.

## Patch and save

1. Use **Fit all** and position Music near **Games sink**. Zoom in until the port rows are easy to target. Use middle drag to pan.
2. Tick **Stereo** on the toolbar. Drag from Games sink’s **monitor_FL** to Music’s first input. Look for a second dashed cable over the compatible target. Release to make the two managed connections. Expect 18 links including the 16 original links. [Pair preview in the three-rack test](reports/M3-D2/pair.png)
3. Select Music and open **Configure ports**. Rename it **Game mix** and use **Advanced port configuration** to relabel an output. Check the changes and choose **Save configuration**. The existing cables should stay in place. The inspector retains the stable identifiers. The raw PipeWire description may still show the launch name.
4. Move the card to a recognisable spot and press **Ctrl+S**. Check **Saved**. The manager persists rack edits and routing immediately. Ctrl+S saves layout and named views separately.

## Reopen

**Same studio.** Close the window, then press Enter at the starter prompt. The manager continues independently. The new window starts in view mode. Check the name, labels, position and both cables. Enter also opens a second viewer while the original editor stays open.

**Across fixture restarts.** Before quitting, enable editing if necessary and use **Ctrl+E**. Choose a unique absolute filename outside the temporary directory, for example `/home/markf/shoal-game-mix.json`. Use **Export saved copy** and check the success message. The [file chooser](reports/M3-D2/export.png) starts in the fixture home. If manual entry is awkward, browse up to the desired folder and then enter the filename. Existing files are protected.

Close the windows and type `quit` at the starter prompt. **This deletes the disposable studio.** Reopen the exported file with the same starter, substituting your path.

```bash
scripts/start-fixture --rack-studio --import-session /home/markf/shoal-game-mix.json
```

The copy has a new session identity and starts inactive. Look for Game mix in **Racks** with no live rack card yet. **Enable editing** → **Review activation…** → **Activate session**. Check the saved position and both restored cables. The live worker and serials are new.

## Optional checks

- Select just one managed cable and delete it. Its sibling stays. In **Routes**, pause the remaining route. Choose **Stop…** on Game mix and review the affected links before confirming. After **Restart…** or **Start…**, the deleted cable stays absent. Only explicit **Resume** should restore the paused one.
- Stop the rack again. In **Configure ports** → **Advanced port configuration**, try adding a third input, moving it up and leaving its channel blank. [Example of a stopped shape change](reports/M3-D2/reshape.png). A channel change replaces that port. Resolve any references first. Pausing retains a reference. Cancel if unsure. **Remove…** also requires a stopped rack without references.
- A change to the graph during a review can disable confirmation. Cancel and review again. A reviewed stop takes down the worker and **all** its live links, including any external ones. Selection alone never gives ownership.

[Acceptance evidence](reports/M3-D2.md)
