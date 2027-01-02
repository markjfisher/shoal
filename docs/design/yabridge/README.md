# VST3 setter dispatch under Wine

Review material only · [Original investigation](../headless.md) · [Draft upstream issue](issue.md) · [Experimental diff](dispatch.patch)

**Recommend an issue with the reproducer first.** The two-file candidate restored all eight tested Arturia plugins and survived both recursive callback tests. The original one-line experiment deadlocks. The candidate still inherits a callback overlap limitation and adds measurable work to endEdit. No installation, publication, production changes or change to the four-second launcher mitigation.

## Source review

The installed build and GitHub HEAD both resolved to [7529c2d6](https://github.com/robbert-vdh/yabridge/tree/7529c2d67330f7507649e903ce90782b58153a95) on 2 January 2027. Searches across issues and PRs for setParamNormalized, performEdit, headless and Arturia/display found no matching correction. [#505](https://github.com/robbert-vdh/yabridge/pull/505) fixed [Bitwig beginEdit/getState deadlock #504](https://github.com/robbert-vdh/yabridge/issues/504) and is present. [#523](https://github.com/robbert-vdh/yabridge/issues/523) discusses another freeze. Its cause cannot be inferred from these tests.

[Steinberg specifies UI-thread calls for both methods](https://steinbergmedia.github.io/vst3_doc/vstinterfaces/classSteinberg_1_1Vst_1_1IEditController.html). Controller readback and processor events are separate. A successful setter and audible changes alone cannot validate a restore.

- [Windows bridge](https://github.com/robbert-vdh/yabridge/blob/7529c2d6/src/wine-host/bridges/vst3.cpp#L504-L524) dispatches setters through the off-thread helper. Outside callbacks it runs on the request thread. The getter directly reads there too. The fixture confirmed off-owner getter execution. Leave getters unchanged for now. They were sufficient for every measured restore once the setter was fixed. Changing them would synchronously queue large controller scans and introduce more recursive wait paths.
- [Vst3Bridge](https://github.com/robbert-vdh/yabridge/blob/7529c2d6/src/wine-host/bridges/vst3.h#L390-L442) splits GUI and non-GUI callback stacks. [MutualRecursionHelper](https://github.com/robbert-vdh/yabridge/blob/7529c2d6/src/common/mutual-recursion.h) forks the outbound message and services nested requests on the original calling thread. JUCE can performEdit from process while holding a recursive mutex. Ardour/Mixbus can immediately echo that edit. Sending the echo to the GUI thread strands the lock owner waiting for its own callback.
- The candidate checks the active non-GUI stack first. Otherwise the GUI helper services recursive GUI work or synchronously schedules an ordinary setter on the Windows owner. No change to process, processor queues, getter, unrelated getProgramName dispatch or wire format. An owner callback into endEdit can itself trigger a setter. The existing plain send blocked the owner in this case, so the second hunk uses the same recursive send as beginEdit and performEdit.

## Independent fixture

[Affinity](fixture.cpp) is a diagnostic Windows x64 VST3 with a single static instance and stubbed nonessential interfaces. [Echo](echo.cpp) is a Linux VST3 client. No Shoal, commercial plugin, plugin GUI, DAW or audio server required. The plugin accepts an ordinary value only on its creator thread and models a stale successful setter elsewhere. It initiates an owner edit at activation, then 100 alternating edits from process with a Windows critical section held across performEdit. The host synchronously echoes each change. This deliberately exercises nonconforming callback behaviour. No actual JUCE instrument in Ardour or Mixbus was qualified.

| Build | Ordinary .25 | Owner echo | Process echo | Additional setter inside owner endEdit |
|---|---|---|---|---|
| Installed and matched source rebuild | Stale | Pass | Pass | Returns |
| GUI helper only | Pass | Pass | Timeout | Timeout |
| Non-GUI stack first, original endEdit | Pass | Pass | Pass | Timeout |
| [Candidate](dispatch.patch) | Pass | Pass | Pass | Pass |

Separate jobs, 9–12 s isolated watchdogs. The GUI-only job stops after the owner echo when the owner tries to enter the process thread's critical section. The setter-only endEdit trial stops before activation returns. The final candidate passed both modes with and without X, plus three additional cold load/process/teardown cycles in each environment. A clean Wine prefix reproduced the stock refusal and the candidate success.

**Limits to discuss upstream**

- In overlap mode the Linux host pauses an audio callback while another thread sends a distinct setter. Both stock and candidate reported `overlap on owner 0`. The helper selects the last active context without request ancestry. A genuinely unrelated setter can run on the callback thread. Serialising behind the callback can deadlock a real echo. Seek maintainer guidance before considering any request correlation change.
- In stall mode an ordinary setter occupied the owner for 250 ms. The candidate's 100 process echoes, starting 50 ms later, took 1,008 / 1,396 / 1,764 µs p50/p95/max. None waited out the stall. **Ordinary setters are synchronous**. A host calling one directly from an audio thread outside recursion could block. The existing request carries no caller classification. Shoal stages controls, forwards audio parameter events and synchronises the controller outside process. Do not generalise this guarantee to all hosts.
- One basic run of 100 full begin/perform/end cycles per build measured 565 / 783 / 1,104 µs on the matched stock rebuild, 597 / 982 / 1,421 µs on the setter-only trial and 870 / 1,272 / 1,458 µs on the candidate. These are process calls with no audio buffers, deliberately generating three synchronous callbacks per call. The additional endEdit fork has a cost. Even the 1.33 ms budget at 64 frames/48 kHz was exceeded in the worst candidate sample. No hard real-time assurance. Other overlapping UI callbacks and commercial DAW behaviour remain open.

## Shoal qualification

Wine Staging 11.23, x86-64, matched yabridge source and Linux side, disposable Winelib host builds (GCC 16, O1, no unity-object LTO). Separate namespaces for processes, mounts, sockets and network, private Wine processes with writable clones of the Arturia prefix. No X variables with SHOAL_HEADLESS=1 or private Sway/XWayland with software rendering. Existing studio files read only. No changes to Shoal validation.

Repeated the [host measurements](../headless.md#compatibility-measurements) using saved settings and a fresh CS-80 capture. Each row passed processor initialisation, finite nonzero signal, restore readback, edit and reversal with the candidate in **both** environments. All eight graphical editors painted. The stock graphical runs passed. Stock displayless failed the edit on all eight. Counts are initial stock displayless bank differences. The new CS-80 capture differed from the earlier fixture.

| Plugin | Stock differences | Candidate no-X RMS before → edit | 200 rapid edits p95 µs no X / X |
|---|---:|---|---|
| JUN-6 V | 1 | .02546 → .000354 | 180 / 182 |
| Rev PLATE-140 | 4 | .00501 → .08740 | 138 / 139 |
| Chorus JUN-6 | 0 | .08248 → .08460 | 70 / 61 |
| Pigments | 0 | .06981 → .000185 | 228 / 315 |
| Mini V4 | 0 | .18655 → .000683 | 205 / 207 |
| Piano V3 | 0 | .02530 → .0000061 | 321 / 475 |
| DX7 V | 0 | .03538 → .0000024 | 177 / 220 |
| CS-80 V4 | 1 | .04166 → .000105 | 459 / 434 |

Rapid edits timed staging, one 256-frame block and offline tick together. All 3,200 final-candidate iterations were under 5.33 ms and all final readbacks matched. Effects use a sine wave. RMS changes alone do not establish exact wet signal fidelity.

A separate paced run held MIDI note 60 while sweeping volume on every block with a concurrent controller tick every two blocks. 1,000 blocks per row at 48 kHz, 256 frames. Process times exclude the controller tick. No non-finite output, silent blocks (peak below 1e-8), late finishes or final control mismatches.

| Instrument | Display | Process p50 / p95 / max µs |
|---|---|---|
| JUN-6 V | Absent | 126 / 171 / 294 |
| JUN-6 V | XWayland | 127 / 178 / 399 |
| Pigments | Absent | 201 / 265 / 426 |
| Pigments | XWayland | 210 / 266 / 430 |

On the private PipeWire fixture the unmodified studio kit supervised a copy of Keys with JUN-6 V, Rev and Chorus. Both runs bound, played MIDI, produced nonzero output and decayed on release. The graphical run opened three simultaneous live editor clients, received three ready replies, played with them open and closed all cleanly. Saved JUN-6 V Volume at 0.27 through rack-plugin, checked the saved scalar, ran verify-editor and render in fresh helpers on the saved chain, stopped the rack and restarted to a new bound worker with native reporting and no fault. These were rack restarts. No desktop service restart, manual Arturia gesture test or late editor qualification. Plugin-originated changes were tested with the Windows fixture.

## Reproduce the upstream case

Use a disposable Linux x86-64 development directory outside /tmp. Follow [upstream build prerequisites](https://github.com/robbert-vdh/yabridge/blob/7529c2d6/README.md#building-from-source), including Wine development tools and VST3 subprojects. Also install MinGW-w64 C++, native g++, bubblewrap and GNU timeout. Copy this directory there. In the copy run

```bash
git clone https://github.com/robbert-vdh/yabridge.git upstream
git -C upstream checkout --detach 7529c2d67330f7507649e903ce90782b58153a95
(cd upstream && meson setup build --buildtype=release --cross-file=cross-wine.conf --unity=on --unity-size=1000 && ninja -C build)
sdk=upstream/subprojects/vst3
x86_64-w64-mingw32-g++ -std=c++17 -static -shared -I"$sdk" fixture.cpp -o Affinity.vst3
g++ -std=c++17 -pthread -I"$sdk" echo.cpp -ldl -o echo
bash run.sh upstream/build basic  # expected exit 1 on stock
git -C upstream apply --check ../dispatch.patch
git -C upstream apply ../dispatch.patch
ninja -C upstream/build
for mode in basic end stall overlap; do bash run.sh upstream/build "$mode"; done
```

The [runner](run.sh) creates a blank prefix and private runtime per call. It expects the four bridge artifacts together in the supplied directory. No install or yabridgectl sync. Tested with staged matching libraries and the experimental host. Local builds reused the existing configured SDK and Meson compilation commands. The clean checkout recipe was not itself run. Assertions must stay enabled. Check ordinary 1, owner echo OK and audio echo OK. Exit 1 reports ordinary mismatch, timeout 124 indicates a hang if initialisation completed. Getter and overlap observations are diagnostic, outside the success code. Compare the intermediate setter-only build by applying just the vst3.cpp hunk. For the GUI-only negative control replace do_mutual_recursion_on_off_thread with do_mutual_recursion_on_gui_thread in the stock SetParamNormalized handler alone.
