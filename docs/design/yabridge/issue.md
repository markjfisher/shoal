# Draft · VST3 controller setters can return success with stale readback under displayless Wine

On yabridge 7529c2d6 and Wine Staging 11.23 (Linux x86-64), I can reproduce setParamNormalized returning success while getParamNormalized retains the old value. This breaks restoring saved scalar overrides on JUN-6 V and Rev PLATE-140. Six additional Arturia VST3s also returned stale values after editing. Processor audio can change independently. Omitting createView made no difference.

[Steinberg documents both calls as UI-thread operations](https://steinbergmedia.github.io/vst3_doc/vstinterfaces/classSteinberg_1_1Vst_1_1IEditController.html). Outside recursion the Windows setter runs on the request thread. In a direct Wine host, owning-thread setters worked immediately. Off-thread changes converged after pumping Windows messages with X and stayed stale without X.

The attached [small Windows plugin](fixture.cpp) and [Linux host](echo.cpp) model this thread dependence without commercial software. Follow the [build instructions](README.md#reproduce-the-upstream-case) and run basic. Stock prints ordinary 0. Expected ordinary 1 and successful owner and audio echoes.

The [experimental patch](dispatch.patch) gives active non-GUI recursion first refusal, then uses the GUI helper. GUI-only dispatch deadlocks on the process-thread performEdit echo with a recursive lock held. The end case also deadlocks when an owner-thread endEdit triggers a setter unless endEdit uses recursive dispatch, analogous to [#505](https://github.com/robbert-vdh/yabridge/pull/505).

Would this be a reasonable direction? In particular, should we address the existing ambiguity between nested and unrelated calls during active recursion first? The overlap case still finds a non-owner setter. The extra endEdit fork also costs time on callback-heavy process paths. The getter remains unchanged pending separate assessment. I would welcome guidance on those constraints before proposing a merge.
