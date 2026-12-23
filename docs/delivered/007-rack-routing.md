# 007 · Rack routing and reconnection

23 December 2026 · [Owner guide](../productionizing/owner.md#rack-connections)

Editor Test exposed two independent causes of silence. ZamComp sent audio to a mixer return with no sends to either output. Removing the microphone cable could also stop the worker with exit status 25.

New racks receive unity sends at creation when the return mapping is unambiguous. Creation keeps output mutes in place. Reopening, editing, importing and recovering existing racks leave their mix alone. The graph flags unmapped outputs.

During live processing the registry can still show a cable after PipeWire stops supplying its buffers. Live workers now accept absent buffers. The callback already clears missing input planes and publishes only to available output buffers. Malformed buffers, failed publication and processor faults still fail their checks. Fixed diagnostic graphs retain strict buffer requirements.

## Verification

The owner confirmed manual mapping restored Editor Test audio before this correction. In a private copy with ZamComp, both output peaks fell to zero after input removal. Signal returned on reconnection. The worker kept its PID through output removal, complete disconnection and reconnection. The repeatable check in `python3 tests/owner/repatch.py` uses the studio kit, a private PipeWire server and synthetic audio. Desktop verification of the new kit remains pending.

## Plugin removal and worker output

PipeWire reported a protocol error when Editor Test lost its worker during removal of the last processor. Both saved routes survived. The dashed rack represents an unavailable worker. Restarting just that rack allows its saved routes to reconnect.

The worker inherited the PipeWire socket on standard output. It now moves the verified socket to a dedicated descriptor before initialising PipeWire and redirects standard output to /dev/null. Standard error was already isolated in the native worker.

On a private graph, opening and closing ZamTube alone did not reproduce the fault. Injecting a standard output message during plugin unload reproduced error -71 and “Rack disappeared” on the old kit. With the fix the same worker continued passing the direct signal. The repatching check now verifies both output descriptors.
