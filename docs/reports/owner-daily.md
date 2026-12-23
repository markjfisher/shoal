# Daily-driver readiness correction · 21 December 2026

**Ready for owner review before a controlled desktop retrial.** The isolated replica recovered a retiring application stream automatically. Removing just its link still required review. The real call, mixed recording, transcript and a comparable hardware counter window are outstanding. Keep Carla and qpwgraph running. No desktop activation or two-day evaluation has taken place on this build.

[Next trial](../owner-preview.md#next-desktop-check) · [Release hashes](owner-daily/release.txt) · [Private checks](owner-daily/checks.txt) · [Accepted trial and rollback](owner-desktop.md) · [UI checks](../history/ui-review.md#controlled-desktop-trial--21-december-2026)

## What the desktop evidence supports

We checked the retained snapshots under `target/owner/trial-e15b066f-20261221T180725Z` before choosing the routing policy. The original **Creation proxy was removed** trace does not identify the event that removed it. The private reproduction establishes a sufficient mechanism and a bounded correction. It cannot retrospectively identify the cause of both desktop pauses.

| Source | Observed metadata | Decision |
| --- | --- | --- |
| Ordinary Chromium in `graph.json` | Chromium binary and application name, Playback stream, neither target property | Apply the saved rule to every matching default stream. Preserve existing Null Audio links. |
| Discord in `discord-mic.graph` and `discord-targets.jsonl` | Same browser identity. Mic Test advertised `target.object=discord_sink` alongside untargeted streams. The silent speaker tests showed no target. | Exclude the explicitly targeted stream from browser restoration. A speaker test without a target can follow Chrome Audio and still miss Recording. Check a real call. |
| Omaview in `omaview-live.json` | Node 378 lacked application ID and process fields. Its Client 238 provided both binary and name. The node also carried `node.target=32`, the Null device. | The client supplies identity. This instance still has a destination, so use **Remember off** for an additive one-time patch. Test persistent matching only on an untargeted instance. |

A populated playback `target.object` or legacy `node.target` takes precedence over automatic matching. Empty values and the invalid ID sentinels −1 and 4294967295 carry no target. This is a conservative interpretation of node properties. It cannot tell who set them or recover preferences hidden inside an app. A wire alone does not establish a choice. Shoal never moves or deletes another participant's link to enforce this policy. Filtering acts on new and restored connections. It does not tear down an existing wire just because a property changes.

The service takes node identity first, then the owning Client's application ID or exact binary/name pair if the node lacks identity. A client ID is only a live join. Late callbacks and recycled IDs cannot lend a new client's identity to a surviving node. Class, media name and port evidence still have to match. Shared runtime identities may cover several apps and changing media names can prevent matching. A name alone is insufficient. Temporary patching remains explicit. Hardware, rack and layout anchors retain unique matching.

## Creation outcomes and private evidence

| Observation | Result |
| --- | --- |
| Refusal before factory dispatch | Replan against the current set. The stale case took five submissions for four confirmed links. |
| Actual factory link observed, then its stream retired before confirmation | The native proxy reported removal without an error. The complete live view in the same generation lacked the original node binding and pair, with the exact peer still present. The manager independently checked that the retired token was the application end and still absent. Three submissions including the retired leg yielded both replacement channels without Resume. |
| Only the in-flight link was removed | The original endpoint survived. The rule remained paused as unconfirmed even with another stream available. Explicit Resume restored both streams. |
| One confirmed left link removed with endpoints present | Partial status and durable divergence. Sibling links survived. Resume restored the missing connection. |
| Identical overlapping streams | Three arrival/departure orders converged in stereo. Existing audible and silent external links survived Forget. With an explicitly targeted sibling present, two successive default streams reached the saved bus independently. The targeted pair kept its original links. |
| Native client fallback | A real private `pw-play` client supplied process identity via Client. Two launches each gained both links and returned to waiting on exit. Recycled-client, missing-identity and destination cases also have unit coverage. |

Only the pending interruption marker of the single automatic application creation can be cleared this way. Missing ports alone, timeouts, generation loss, proxy errors and ambiguous outcomes supply no retirement authority. The deterministic barrier holds confirmation in the QA supervisor after a real dispatch. It is absent from the release. No production delay, retries on a timer, driver changes or additional processing permissions were added.

## Owner interface

- A stationary rack double-click opened Master with the inspector closed and again with it open after resizing and zooming. Opening the inspector no longer counts as a window resize. At an obscured right edge the panel waits for egui's double-click interval.
- In managed edit, **Save and close** persisted the moved rack and a named view in one revision. A new window restored the position. Routes, rack documents and live link identities stayed unchanged. Layout requests retain edit, revision, session, selector and profile checks. The profile test permits positions and bookmarks and rejects pinned route changes.
- [Routes requiring review](owner-daily/review.png) grouped the paused pair ahead of 39 healthy routes. Both Resume buttons worked without scrolling. Forget is separate. Expand stream details for matches, skipped targets and current destinations.
- [Master controls](owner-daily/owner-mixer.png) showed locked input gain and available output trim. Managed edit permits application patching, layout, output attenuation and mute. The service still enforces the processing and routing limits. Remember explains one-time patching. Native labels use the verified desktop server evidence to distinguish owner hardware from the isolated fixture. Desktop presentation still needs owner confirmation.

## Clarett and outstanding acceptance

The accepted desktop trial recorded capture ERR **51 → 54** over roughly two hours of varied use. During the 190-second GUI check ERR stayed at 54. A passive Carla/qpwgraph reference on 21 December from 20:20:34 to 20:23:34 UTC gave 181 observations at 48 kHz / 1,024. Capture stayed at **54**, playback at **0** and Carla at **0**. No test audio or routes were introduced on the desktop. These unequal windows cannot establish a rate difference, cause or sample continuity. Use matched ordinary work in the [next check](../owner-preview.md#next-desktop-check).

The [historical D5 verdicts](../milestones/D5-synchronous.md), upstream dependencies, inhibited setup risk and active-processing stop rules stand. Keep the archived desktop traces and candidate. The replacement uses the same template, helper, plugin hashes and working session (revision 176, 39 studio routes and two enabled Chromium channels). The service and attached GUI should come from the same release because the canvas now carries destination metadata.

## Qualification record

The final build passed the focused retirement, target and native-client suite, the existing stream suite, all nine owner desktop scenarios on the replica, M0 inventory, ten M2 managed GUI scenarios and 18 M2 service scenarios including both divergence variants. Rust tests passed 68 with four opt-in tests skipped (desktop identity, two native signal fixtures and the SDK amplifier). Formatting, default and service checks and owner Clippy with warnings denied passed. This focused run reuses the previous processing evidence.

During test development the player needed a separate private adapter config and a continuous silent input. A resize helper assumed the inspector was closed, so the test now waits for the changed canvas height with the inspector open. An early GUI teardown truncated the last QA frame. The final run includes the post-Resume frame and completed without a reader error.

The previous release is preserved in `target/owner/voice/release-e15b066f`. All seven hashes verified in the replacement kit. Both the template and working document validated. The original rack plans and 39-route prefix matched. Four plugin numbers differed in JSON decimal spelling and were identical as 32-bit floats. Working SHA-256 remained `458a996b1ef962c9854d54ae725514faaff3315b84b66fa38e925264ad30c9e8`. No owner session migration or reset was needed.

## Reproduce privately with the local kit

Use the retained replica and sibling helper under `target/owner/daily`. The QA executable uses owner-preview, gui-qa and service-qa. Only the forced timing cases replace the owner supervisor. The graphical tests use a private Sway display and attach to the release supervisor.

```sh
export SHOAL_OWNER_DAILY=1 SHOAL_OWNER_VOICE=1 SHOAL_OWNER_ROUTING=1 SHOAL_OWNER_STREAMS=1
export SHOAL_GUI_CLI="$PWD/target/owner/daily/gui-qa"
export SHOAL_SERVICE_CLI="$SHOAL_GUI_CLI"
python -B tests/owner/daily.py
python -B tests/owner/streams.py
for case in daily review workflow incident scope ownership feedback partial fault; do
    python -B tests/owner/desktop.py "$case" || break
done
python -B tests/m0/check.py
python -B tests/m2/managed.py
python -B tests/m2/service.py
```
