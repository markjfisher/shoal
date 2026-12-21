# Routing responsibility after the first desktop trial

**Owner decision · 21 December 2026 · Target behaviour.** This decision predates the [integrated correction](../reports/owner-routing.md). The owner subsequently approved explicit single-wire external removal for this delivery.

Shoal processes audio, edits the PipeWire graph and maintains the user's saved routing intent. PipeWire remains authoritative for observed topology. Shoal has no system-wide privacy or access-control role. It neither infers which inputs are microphones or sensitive nor judges who may listen. No trust lists, monitoring exemptions or application-specific permissions are needed.

## What matters when a link changes

Ask two questions independently. Did Shoal perform the requested edit correctly? Does the current graph demonstrably break a requirement for safe or correct processing? A link can be external and still form a feedback loop. A link can be owned by Shoal and still be wrong.

| Observation | Required response |
| --- | --- |
| Another client reads a capture port, rack output or bus | Show the connection normally. Preserve processing, intent and ownership. Multiple consumers of raw and processed signals are ordinary fan-out. |
| A stream moves between buses, a meter opens or a new source joins a mix | Update the graph. Fan-in and fan-out alone never justify a warning, pause or disarm. Evaluate actual signal paths and output limits. |
| An external link already satisfies an intent | Show it as externally owned. Do not create a duplicate, adopt it or delete it when releasing Shoal's links. |
| Shoal creates a wrong or duplicate link | Treat this as a failed edit. Report expected and observed endpoints. Compensate only confirmed links from that operation, expose incomplete cleanup and contain any unsafe output. |
| A managed link disappears externally while endpoints remain | Persist divergence for that intent. Do not fight the other writer. Keep independent paths running. |
| An endpoint temporarily disappears | Retain intent. Resolve stable identity before eligible restoration. Preserve deliberate pauses and explicit worker recovery. |
| A verified feedback cycle, invalid output, lost required binding or processing fault compromises a path | Prevent the edit or inhibit the affected processing. Preserve independent paths. Stop all processing only if the fault actually compromises a shared requirement for safe operation. |

An unrelated graph revision can invalidate a pending edit without invalidating running audio. Revalidate stale edits. Preserve explicit editing permission, typed endpoint checks, generation checks, durable commits, stereo rollback and whole-selection deletion guards. Editing never transfers ownership. The approved R02 exception requires separate consent for a specific external wire. Automatic cleanup and batch deletion still require ownership.

The owner's Voice chain must supply the configured wet signal. On failure Shoal must never substitute a dry path. A separate application may intentionally read the very same unprocessed input. Both requirements can hold simultaneously.

## Desktop workflow

Allow the user to connect Chromium to Chrome Audio while retaining Null Audio as the default. Distinguish adding an independent feed from moving a stream. Offer remembered routing by stable application and endpoint identity. Identity selects a saved rule and grants no privileges. Ambiguous matches leave the stream alone. Handover preferences coordinate migration between routing managers. They do not authorise or forbid external consumers.

Keep a responsive supervisor inspectable when it inhibits a path. Show the failing condition, evidence, affected endpoints, edits, ownership, remaining processing and recovery action. Distinguish inactive, disarmed and disconnected. Report actual per-worker render authority.

## Proposed private acceptance before another trial

1. Exercise an application move alone, meter fan-out alone, then both together. Repeat fan-out from raw capture and processed outputs with arbitrary client names. Require zero spurious disarms, restarts, pauses or changes to existing managed link serials, and uninterrupted reference-checked audio on unchanged paths. Score any delivery failure independently.
2. Add and remove independent contributors. Verify the expected sum, no duplicate Shoal feed and no takeover of external links. Contrast an incorrect Shoal edit with an independent connection between the same endpoints.
3. Exercise application restart, ambiguous matches, stale edits, interrupted stereo creation, external deletion and endpoint return. Verify saved intent, ownership, explicit pause and recovery rules.
4. Introduce real feedback, invalid output and worker loss. Verify containment, no automatic dry substitution, preserved unaffected branches and actionable diagnostics. Retain existing signal, latency, scheduling, recovery and rollback gates.

The observed meter links were sufficient to violate the old guard. The initiating event was not logged precisely. The two additional driver errors remain unattributed. Preserve both observations and all prior acceptance verdicts.
