# Remembered application streams · owner retrial

[Runbook](../owner-preview.md) · [Candidate checksums](owner-streams/release.txt) · [Previous qualification](owner-routing.md)

## Desktop evidence and rollback

The 278b8cda trial failed stereo restoration. In the first restart, the left request was refused before dispatch because its preview was stale. The saved rule became paused and only the right channel connected. The owner heard one channel. Explicit Resume restored the left without replacing the right. The first trace lacks the exact competing selector at refusal.

On the monitored repeat, the second stream appeared 115 ms after the first. Both had the same application, stream, class and channel metadata. Both connected to Null. Only the first initially reached Chrome Audio. The owner heard silence. The second stream received stereo links about 26 and 52 ms after the first disappeared, roughly 15 seconds after startup. We did not measure the content of each stream. Playback began immediately after returning to Carla and qpwgraph according to the owner.

The working supervisor was stopped before replacement. All workers and rack ports disappeared. The same 16 external link serials remained. After owner restoration, 41/41 original endpoint pairs, device levels and defaults matched. Playback was confirmed. Wet microphone confirmation after rollback is outstanding. The Clarett error count rose from 50 to 51 during inhibited setup on the earlier candidate. Setup risk and all public D5 failures remain recorded. The trial ended before the remaining microphone, line, recording, parameter and GUI reconnect checks.

Private evidence stays under `target/owner/trial-278b8cda-20261221T165217Z`, including `restoration-review.md`, `repeat.jsonl`, the pre-rollback document, graph snapshots and checksum lists. No identifying session data or audio is published here.

## Correction

- Existing application rules cover all matching stream nodes, including later arrivals. Matching retains the exact application ID or binary/name fallback, stream name, direction, class, port and channel. No persistent runtime IDs, new schema, browser-specific policy or startup timer. The peer and each port must resolve uniquely. Layout, device, rack and application-to-application resolution remain unique.
- Planning checks every concrete pair for feedback, conflicts and ownership. The routing worker revalidates the selected pair. Every bound link retains its own token. An existing external match satisfies only its corresponding pair, without transferring ownership. Stream retirement leaves other bindings intact.
- A same-generation stale refusal before dispatch of an automatic application creation clears that operation's interruption marker and returns to normal reconciliation. Manual edits are never replayed. Uncertain outcomes and external link-only removal still require review.
- A channel is satisfied only when every matching stream is satisfied. A missing or paused application channel produces partial status. A deliberate removal pauses that saved channel rule, preserving the other live links. Explicit Resume fills the gap. Forgetting a shared channel rule requires review in Routes and releases only owned matches.

## Private qualification

The isolated M0 fixture uses two independent PipeWire adapters advertising identical playback metadata. Tests inspect both endpoints and serials in the real private registry. They verify routing, not the timing or contents of a real browser's audio.

- Two streams present at startup, staggered arrivals in both orders, first or last arrival retiring, and rapid consecutive joins all converged to one FL and one FR link per stream. The original Null links and an external Chrome match survived, including through explicit Forget.
- The existing QA-only dispatch barrier admitted a second stream after the first FL intent was durably marked in flight. Five submissions produced four confirmed links with neither channel paused. The QA delay is absent from the release.
- Removing one of four live links externally yielded partial status and a durable divergence pause. No automatic recreation followed another observation. Explicit Resume restored that link alone.
- The private GUI workflow covered stereo creation, persistence, temporary routing, external removal consent, overlapping streams, service restart, Resume and Forget. The revised expectation supersedes the earlier ambiguous-stream refusal. The original trial failure remains a failure.

[Selected test output](owner-streams/checks.txt) covers the focused stream checks, seven private desktop scenarios, all 18 M2 service scenarios including both divergence cases, and the owner build tests (66 passed, four ignored). Owner Clippy with warnings denied and the service-only build check passed. An early test attempted Resume before arming and was correctly refused. The test now explicitly arms the isolated replica for that case. A GUI harness launch timed out when the shared debug output path was reused. The final run used a dedicated QA binary. No production timers were added.

The earlier release is retained in `target/owner/voice/release-278b8cda`. The corrected binary and its original helper, studio template and plugins passed all seven checksum checks. The current working document matched the pre-rollback copy byte for byte.

For reproduction use the local kit and a separate QA executable. The normal supervisor in `target/owner/streams/release` is the pinned build. Only the deterministic stale injection uses a QA supervisor. The other GUI cases attach a QA window to the pinned service.

```sh
export SHOAL_OWNER_VOICE=1 SHOAL_OWNER_ROUTING=1 SHOAL_OWNER_STREAMS=1
export SHOAL_GUI_CLI="$PWD/target/owner/streams/streams-qa"
python -B tests/owner/streams.py
for case in workflow incident scope ownership feedback partial fault; do
    python -B tests/owner/desktop.py "$case" || break
done
SHOAL_SERVICE_CLI="$SHOAL_GUI_CLI" python -B tests/m2/service.py
```

## Owner gate

Keep Carla and qpwgraph running until the next controlled handover. The unchanged working session is revision 64 with two enabled Chromium rules. No manual recreation should be needed. Verify immediate stereo and retained Null routing during overlapping startup, then repeat with simultaneous playback. Confirm survival of the remaining stream and both channels when a peer retires. Continue the outstanding trial checks only after this passes. No two-day evaluation is authorised.
