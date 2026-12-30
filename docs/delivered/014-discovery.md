# 014 · Discovery headroom

30 December 2026 · R05, R08, R12 · [Design and measurements](../design/discovery-headroom.md)

**Discovery accepted on desktop.** Following installation of seven additional Arturia plugins through ASC and yabridge, the owner confirmed all seven appeared. Shoal reported 74 libraries, 74 plugins and 1.46 MiB of metadata (9.1%). Rescanning was nearly instantaneous with uninterrupted audio.

## Follow-up · Bridged VST3 worker startup

Hosting correction awaiting desktop review. The live service reported Keys quarantined by the control watchdog. Its saved session already contained Jun-6 V. The earlier rejected two-instrument edit remained in the GUI's local error history. The rack header now includes the actual worker fault and successful operations demote earlier errors to a history link.

The original kit saved the single-plugin edit in 1.58 s in isolation, then quarantined the worker about 583 ms after the reply. The 600 ms heartbeat deadline runs from the previous heartbeat. Jun-6 V has 274 ports, below the former threshold of more than 1,024. The resolved yabridge Windows module link now qualifies VST3 processors for the same bounded lifecycle allowances as large banks, including retirement. This hint grants no loading authority. Fingerprinting, validation, 2 MiB aggregate capacity and steady-state watchdogs are unchanged.

## Private checks

Staged service, private PipeWire, isolated Xvfb and disposable Wine overlay. Each installed plugin was inserted alone into a modular rack, acknowledged by the worker, driven by MIDI notes or synthetic stereo input, then removed. The worker remained bound with the same PID and acknowledged the empty graph. Times are individual observations from the insertion reply to worker receipt, excluding verification and save. Peaks are linear rack output levels. These checks establish signal flow, not preset fidelity or editor compatibility.

| Plugin | Ports | Receipt ms | Peak |
|---|---:|---:|---:|
| Jun-6 V | 274 | 651 | 0.051 |
| Mini V4 | 675 | 766 | 0.112 |
| Piano V3 | 196 | 778 | 0.083 |
| CS-80 V4 | 824 | 859 | 0.075 |
| DX7 V | 1,166 | 1,008 | 0.060 |
| Pigments | 2,475 | 3,444 | 0.128 |
| Chorus JUN-6 | 107 | 467 | 0.277 |
| Rev PLATE-140 | 114 | 523 | 0.277 |

An isolated service restart with a copy of the saved Jun-6 V processor reached bound and acknowledged in 978 ms. Stopping that private worker with SIGSTOP after startup produced Control watchdog in 586 ms. Desktop quarantine was left in place. After upgrade, use Managed Edit and Restart on Keys if the hold persists.
