# VST3 setters succeed but Arturia controllers report stale values under displayless Wine

Arturia JUN-6 V and Rev PLATE-140 fail to restore saved parameter overrides in Shoal without a display. I tested [yabridge 7529c2d6](https://github.com/robbert-vdh/yabridge/tree/7529c2d67330f7507649e903ce90782b58153a95) on Arch Linux x86-64 with Wine Staging 11.23.

**Expected** — Controller readback reflects the successful edit, as it does with X11.

**Actual** — `setParamNormalized` succeeds, but JUN-6 V Volume stays at 0.33917 instead of 0.31652 and Rev Drive stays at 0 instead of 0.688. Skipping `createView` made no difference.

**Direct Wine test** — With both Windows plugins loaded independently of Shoal and yabridge, setters worked immediately on the creating thread. Off-thread changes took effect after pumping Windows messages with X11 and stayed stale without X11. [Steinberg specifies UI-thread access for both setter and getter](https://github.com/steinbergmedia/vst3_pluginterfaces/blob/4f547e8e102b47de4a8b8aaf343c73b700786372/vst/ivsteditcontroller.h#L517-L525).

**Synthetic reproducer** — [Build and run without Shoal or commercial plugins](https://github.com/markjfisher/shoal/blob/37d59c48f368af6babac344ba62ff701c12a9340/docs/design/yabridge/README.md#reproduce-the-upstream-case). The fixture deliberately models thread-sensitive readback. Stock reads 0 after setting 0.25. The [experimental patch](https://github.com/markjfisher/shoal/blob/37d59c48f368af6babac344ba62ff701c12a9340/docs/design/yabridge/dispatch.patch) reads 0.25 and passes the recursive callback checks.

The candidate preserves active non-GUI recursion before dispatching ordinary setters to the owner. GUI-only dispatch deadlocked on a simulated audio-thread `performEdit` echo. An owner-thread `endEdit` echo also needed recursive dispatch. The getter is unchanged.

[Qualification](https://github.com/markjfisher/shoal/blob/37d59c48f368af6babac344ba62ff701c12a9340/docs/design/yabridge/README.md) found that unrelated setters can still inherit an active callback thread and recursive `endEdit` adds measurable overhead. Ardour/Mixbus remain unverified.

Would you favour this approach, or distinguish recursive echoes from unrelated setters first? How would you prefer to protect `endEdit` on callback-heavy audio paths?
