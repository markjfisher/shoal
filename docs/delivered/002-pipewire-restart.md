# 002 · PipeWire restart recovery

**Confirmed in daily use · 23 December 2026** · R03, R08, R12 · Commit `cadade77` · Kit `861049a87705bdcb`

## Desktop result

The owner forced a restart of PipeWire, pipewire-pulse and WirePlumber while watching the open graph. Shoal rebuilt the connections and audio worked again without restarting Shoal. Chromium automatically recreated its stream.

Omaview resumed playback after seeking or reopening the file. Play and pause alone did not recreate its stream. Shoal can restore a route once an application supplies its endpoint. The cause of Omaview’s behaviour was not established. This observation requires no follow-up.

## What changed

The service now rechecks the configured endpoint and PipeWire process after loss, even when systemd retains the same listener. It retires the old workers, bindings and permissions, waits for a fresh graph and reconciles saved intent. The canvas stays subscribed during synchronisation. See the [owner guide](../productionizing/owner.md#if-pipewire-restarts).

**Private evidence · 23 December.** [Restart regression](../../tests/production/restart.py) restarts a private server under the same authorised PID. One running service restored five racks and 39 saved routes with one link each. Two external links stayed absent. A late capture device returned with a different ID. The canvas subscription survived. A second restart without the canvas retained a deliberate stop, paused route and fault hold. Session bytes stayed unchanged across both restarts. Normal stop worked during an outage. The IPC regression accepts level updates with the same ticket and still rejects a revision gap.

## Original incident and regression criteria

**Original incident · R08, R12 · 22 December 2026.** With Shoal running, the owner restarted PipeWire, pipewire-pulse and WirePlumber to reload `99-custom-sinks.conf` after removing three unused Master nodes. Shoal did not recover. **Retry (R)** reattaches the GUI to the service and did not restore audio. The logs do not establish which service or worker operation failed.

**Verified workaround.** Once PipeWire was back, the owner ran `shoal stop` then `shoal start`. All five racks resumed rendering. The live graph had 35 active links and four saved routes waiting for absent Chromium and Omaview streams. Revision 564 was unchanged. Use this workaround on older builds.

**Acceptance criteria**

- Detect loss of the PipeWire server with or without the GUI attached. Show the disconnected state, discard stale object identities and reconnect when the configured server returns.
- Rebind devices by stable identity, recreate healthy workers and restore saved routes once. Preserve deliberate stops, pauses, fault holds, external ownership and layout. Leave absent endpoints waiting. Avoid duplicate workers, duplicate links and session revision changes.
- Verify recovery without restarting Shoal or pressing **R**. If recovery cannot complete, identify the affected path and provide an actionable recovery step. Confirm that normal shutdown still works.
- Retain this incident as a regression case. Record the trigger, observed failure and verified recovery for future interruption reports. Update the owner guide with the supported behaviour and any remaining limits once verified.
