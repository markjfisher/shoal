# Owner preview · live application routing · 21 December 2026

[Trial sheet](../owner-preview.md) · [Release hashes](owner-routing/release.txt) · [Operating principles](../milestones/routing-scope.md)

**Ready for owner review under the approved inhibited-setup exception.** The strict startup assertion failed once. Active processing and fault containment passed. Public D5 remains failed. No desktop service start, hardware or production graph access in this qualification. Keep Carla and qpwgraph running until a separately authorised trial. The studio template, helper and plugin fingerprints match the [socket pin](owner-socket/release.txt). The old kit remains under `target/owner/voice/release-socket`. The corrected kit is in `target/owner/voice/release`. The working copy (revision 47) and release template (revision 1) both validated offline and matched after normalising the revision and float32 representation. No hardware selectors, audio recordings or executables are included here.

## What went wrong

The previous supervisor treated extra links on protected ports as a loss of render authority. The CLI also described an armed owner studio as a safety-muted private fixture. Chromium lacked an application ID, the canvas did not directly enable editing, and the service refused live patch commands. Finally a supervisor fault ended the GUI's canvas subscription.

[Private before and after](owner-routing/routing.log) used five supervised workers and 41 links including two fixture bridges. Connecting an application to Chrome alone retained authority on both builds. Adding a raw capture tap on the old build disarmed all five workers and left 19 links at observation. The new build retained 42 links including the tap and all five grants. This reproduces a sufficient cause of the pavucontrol incident. We did not replay the desktop UI or establish the precise order of its first triggering event. The two historical driver errors remain unattributed.

## Behaviour and boundaries

- The service verifies the pinned document and its 39 required routes at arming. Each rack connection carries the reviewed endpoint pair, link token and incident worker identities. A generation can receive authority only after complete binding, ownership confirmation and explicit review. A replacement being visible never grants it permission. Other saved connections reconcile independently.
- **Managed · view** toggles editing in the owner window. **Remember** defaults on. Stereo remains optional. Dragging adds a feed alongside Null Audio. The preview supports playback streams to virtual sinks and virtual sources to recording streams, with no change to defaults. A saved application route requires a unique ID or binary/name fallback, stream name, class, exact port and channel. This is a selector with no security significance. Identical simultaneous streams cannot be distinguished. A still-valid prior binding stays put. A changed stream title or missing metadata can prevent matching. Use temporary patching for a one-off connection.
- A saved external match stays external. Forget its intent separately. An unsaved external wire requires a single selection, explicit confirmation and edit permission. The manager and PipeWire dispatch thread check the exact identity, endpoints, serial, contributors and generation/revision. Only removal observed in the graph confirms success. No replay, adoption or batch external deletion. The server API addresses the final destroy by global ID. Revalidation cannot provide an atomic server-side serial comparison. Avoid intentional concurrent replacement during confirmation.
- A missing managed wire with endpoints present pauses the intent. Losing a required rack connection inhibits the affected worker, with its route number and link ID in diagnostics. A returning endpoint cannot clear that pause. A failed peer can withdraw its ports without retiring a surviving worker. Feedback blocks Shoal edits and can quarantine affected racks. Shoal never orders deletion of a foreign return as automatic remediation. Links on a retired port necessarily vanish with it.
- Live service faults stay inspectable. A globally incomplete registry freezes observation and editing. Without the shared complete graph the workers cannot verify bindings and feedback, so they stop. The GUI can resume observation when the graph returns, while processing remains inhibited. A broken IPC connection or lost event ordering still requires resynchronisation. No dry substitution, capture classifications or consumer access policies.

[Remembered stereo alongside Null](owner-routing/remember.png) · [Reviewed external removal](owner-routing/external.png) · [Voice quarantined, four live](owner-routing/partial.png) · [Shared disarm, GUI attached](owner-routing/fault.png)

## Private evidence

The release service ran at 48 kHz / 1,024 on isolated M0 graphs. Interaction tests used headless Sway and a GUI test client from the same sources. The synthetic browser reproduced the missing application ID and stable Playback metadata. Its adapter has monitor ports where Chromium supplies output ports. Real policy behaviour and the stability of actual stream names across launches remain desktop trial questions.

**Routing passed.** The [GUI and service exercises](../../tests/owner/desktop.py) covered remembered FL/FR, an unsaved feed, preservation of the silent link, external cancellation, stale consent, single-wire deletion, endpoint recreation, ambiguous identity, a deliberate break, reopening while absent, explicit Resume and forgetting. A separate test refused missing permission, missing consent, serial mismatch, replacement and attempted removal of a saved match. A contributor already present at arm was accepted. Shoal refused the equivalent out-of-scope edit to that virtual source. A real wet return quarantined Voice and preserved the other four PIDs and grants. The attached GUI resumed a paused route, and the replacement remained inhibited until review. Cold reopening preserved both the pause and the independent worker hold. Normal stop, emergency stop, fresh inactive launch and synthetic previous-owner restoration passed.

**Short signal checks.** Each [recording](owner-routing/signals.log) scores 128 fixed blocks on 14 receiver channels, 1,835,008 samples. The oracle uses source ordinals and the established driving capture monitor contract. It never fits an offset to received audio. All cases had zero sample failures, zero reported xruns and no late worker renders. Maximum absolute difference across the supervised cases was 1.79 × 10⁻⁷ against the independent LADSPA reference (limit 10⁻⁵). The matched control retained its separate exact and 10⁻⁶ bounds.

| Exercise | Driver incomplete cycles | Verdict |
|---|---:|---|
| Matched native control and supervised studio | 0 each | Pass |
| Stereo move alone, taps and mix contributor alone, [combined](owner-routing/desktop.gz) | 0 each | Pass, existing serials, applied sequences and grants retained |
| Additional nonzero Music lanes into Games and thus Master | 1 during inhibited setup | Mix passed, strict startup failed |

**Preserved startup failure.** The [sum trace](owner-routing/sum.gz) records driver 17 incomplete at 713624689118953 ns, 874.681 ms before the first source callback and 1,109.361 ms before stimulus. The fixture stages muted, then creates the source and connects all probes before requesting authority. This falls within the owner's fully inhibited setup exception. Shared scheduling can still be disrupted. The extra feed carried signal in 114 of 128 blocks on each side. An initial test incorrectly required nonzero signal in the very first block. Checking activity across the captured window and rescoring the same recording retained every sample comparison and the failed all-cycle assertion. No timing workaround or root cause inference.

**Ten minutes passed.** [Capture log](owner-routing/soak.log) · [timings](owner-routing/soak.gz) · [control edits](owner-routing/adjustments.json) · [independent replay](owner-routing/long.log) · [local capture hashes](owner-routing/local.sha256). All 403,200,000 output samples met the existing limits. The four wet channels matched exactly. Peak error elsewhere was 2.98 × 10⁻⁷. All 28,125 driver cycles completed on time with zero xruns, worker faults or progress discontinuities. Driver start to completion p99 was 0.940 ms and maximum 4.253 ms, leaving at least 17.08 ms at this quantum. Peak worker render time was 2.874 ms (Voice). The exercise included trim, mute, application join/leave and two GUI kills. Other private regressions ran concurrently for part of the window.

**Fault containment.** [Independent replay](owner-routing/injections.log) used a synthetic two-worker pair and the [synchronous contract](../milestones/D5-synchronous.md). The fixture now replaces the entire multi-processor Voice chain with the single injector. Its original one-plugin assumption failed discovery before staging.

| Injection | Quarantine upper bound | Correct independent blocks | Driver incomplete |
|---|---:|---:|---:|
| Control | — | 39/39 | 0 |
| Invalid output | 73.83 ms | 61/61 | 0 |
| Plugin kills worker | 28.22 ms | 59/59 | 0 |
| Callback stall | 760.35 ms | 92/92 | 34 |

Process containment, independent signal continuity and explicit recovery passed. Shared scheduling was disrupted by the stall, with 34/34 missed obligations attributable to it. The detached target was unavailable on the original driver for 15, 15 and 49 blocks respectively. Absent audio is not scored as silence. The independent worker retained its PID, binding, generation, controls and links. Each replacement required fresh ownership and re-arm.

## Regression and reproduction

[Regression summary](owner-routing/regressions.log) covers M0, M1 read-only and nine patch cases, M2 service and ten managed GUI scenarios, C4 including private WirePlumber convergence and divergence, and the owner-feature Rust suite (66 passed, four opt-in tests skipped). Service, GUI and studio compatibility builds passed. Owner Clippy passed with warnings denied. A separate strict service-only lint run flagged the existing conditional `and_then` in `muted.rs:265` when native pumping is compiled out. That unchanged block remains outside the routing fix. The prior whole-studio disarm expectation for one broken rack link and the refusal of an independent mix contributor are superseded by the [approved scope](../milestones/routing-scope.md). All historical verdicts, including [public D5](../milestones/D5-synchronous.md), remain unchanged.

With the local kit, from the checkout root, these commands use only private fixtures or offline evidence. Use fresh directories for new signal recordings. Do not overwrite the retained captures under `target/owner/routing`.

```sh
export SHOAL_OWNER_VOICE=1 SHOAL_OWNER_ROUTING=1
export SHOAL_GUI_CLI="$PWD/target/owner/routing/gui-qa"
python -B tests/owner/desktop.py --legacy
for case in incident scope workflow ownership feedback partial fault; do
    python -B tests/owner/desktop.py "$case" || break
done
python -B tests/owner/operations.py handover_policy refusals missing exercise divergence held
for case in control supervised move taps desktop; do
    python -B tests/owner/score.py "$case" || break
done
python -B tests/owner/long.py
for case in fault0 fault3 fault1 fault2; do
    python -B tests/owner/replay_fault.py "$case" || break
done
# Expected to fail the original all-cycle assertion on this recording
python -B tests/owner/score.py sum
```
