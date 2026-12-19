# M3 Slice B · Native rack boundaries and isolation

19 December 2026 · [Approved gates](../milestones/M3.md#delivery-and-acceptance) · [Headless owner instructions](../../tests/m3/README.md#headless-reproduction)

**Owner review required before C.** The shared-driver kill/stall gate passed. The required steady signal and dedicated impulse cases passed. One additional churn repeat produced unexplained incorrect audio despite clean counters. Treat the overall result as qualified. I recommend keeping the per-rack process direction and investigating that repeat before committing to service integration.

## R08 and R12 · Isolation decision

[Matched intervals and interventions](M3-slice-B/isolation.jsonl) cover two independent mono paths with separate source, worker and receiver processes sharing Private-Driver 14. Five kills and five stalls per quantum each included one idle and four busy victims. Each trial had a healthy control interval. Idle controls exceeded two seconds without callback progress or a false stall. SIGSTOP suspended the entire victim. A private-pipe watchdog checked responsiveness with a 250 ms timeout and required callback progress only when active. The supervisor quarantined by SIGKILL, waited for process exit and verified removal in a fresh dump. No restart or bypass was attempted.

| Frames | Intervention | Trials | Unrelated samples | Max detection ms | Max reap ms | Max observed removal ms |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1,024 | Kill | 5 | 282,624 | — | 1.103 | 17.654 |
| 1,024 | Stall | 5 | 282,624 | 250.305 | 251.408 | 268.237 |
| 256 | Kill | 5 | 283,392 | — | 1.117 | 18.934 |
| 256 | Stall | 5 | 283,136 | 250.297 | 251.404 | 268.282 |

**Unrelated path.** All 1,131,776 samples matched. Zero callback gaps, extra xruns, missed callback deadlines, changed link serials or wrong samples versus clean controls. The longest unrelated receiver interval during interventions was 21.659 ms at 1,024 and 5.671 ms at 256. Callback spacing includes dispatch jitter and differs from execution duration.

**Affected path.** Each busy stall caused one clock discontinuity at the victim's downstream receiver. Longest inter-callback intervals ranged from 255.35–267.22 ms at 1,024 and 250.82–251.55 ms at 256. The direct kills produced no observed receiver clock gap. Unavailable victim buffers are permitted. Every received nonzero sample on that path was checked against the wet signal. No dry leak or replay was detected. Only the expected worker, ports and dependent links disappeared. All workers were reaped. A killed process cannot supply final counters, so its paired clean interval provides the worker baseline.

This establishes containment for these interventions on this driver. Process isolation alone cannot guarantee real-time scheduling isolation. A callback-only hang with a responsive control loop, hardware drivers, malicious code and plugin faults were not tested.

## Test boundary

A disposable Python supervisor launches a private M0 daemon and independent native filters. The server has one synthetic driver, no hardware and no connection to the desktop graph. The fixture verifies the core PID and name. The supervisor matches the bound global ID received on each child's private pipe, client PID, node name, serial, class and every declared port key, direction and DSP type before linking. The synthetic IDs and parent pipe establish experimental identity only. Durable session binding and recovery remain outside B.

The test-only C host drives the accepted Rust renderer. The source and receiver are separate processes using the common driver clock. The three configurations use direct links, nine filters hosted by one process, or nine separate worker processes. In-process filters still have independent PipeWire connections. This measures process placement without adding an aggregate mixing bus. The supervisor never carries audio.

Measured on Arch x86-64, Ryzen 9 7900X, PipeWire 1.6.12, WirePlumber 0.5.19, Rust 1.98.1, GCC 16.2.1 and Python 3.14.10. Callback policy 1073741824 is SCHED_OTHER with RESET_ON_FORK. The synthetic server provides no hardware latency or privileged scheduling guarantee. Some suites ran concurrently on separate private servers. Compare differences cautiously.

## R01 and R04 · Identity and wake

[Boundary observations](M3-slice-B/churn.jsonl) include the failed repeat first, followed by a complete independent rerun. The latter passed all 60 cycles. Each set of 20 cycles shuffled link creation and removal on 1×1, 2×2 and 3×5 racks. The middle input of the asymmetric rack was alternately disconnected and restored. Its slot went silent, higher channels retained their indices and the two unmapped outputs stayed silent. The fixture verified active and idle states and stopped callback counters. Each set saw exactly 270 intended link additions and removals, five nodes including the probes, 28 ports and no unexpected audio globals or changed defaults.

| Policy case | Result |
| --- | --- |
| No policy, Audio/Filter | No defaults, no automatic links. |
| Private WirePlumber policy, Audio/Filter | No automatic links or default changes. Five adapter setup failures, one for each DSP node. |
| Private WirePlumber policy, Filter with audio type and filter category | Same links and stable defaults. No additional policy log entries. |

Both policy cases already had six Lua warnings before launching filters. The installed node/create-item.lua attempts audio-adapter setup for Audio/* classes. The generic class avoided those attempts. Prefer validating the generic class with the real patchbay before adopting it. Keep native DSP ports and explicit linking in either case.

**Unresolved repeat failure.** One additional no-policy churn run overlapping a second private signal test failed on cycle four. The receiver counted 3,584 wrong channel samples. Channel zero had an extra marker 256 samples after a valid one. No reported xruns, callback overruns, gaps or identity changes explained it. This was outside the dedicated latency and kill/stall experiments. The final sequential rerun added interval and previous-block diagnostics and retained the original assertions. It passed. Concurrency is a possible contributor, not an established cause. Retain this as a reliability issue even though the required runs succeeded.

## R04 and R08 · Live signal, timing and resources

[Per-process results](M3-slice-B/signals.jsonl) show the requested 48 kHz configurations actually negotiated. All eight runs passed with zero absolute sample error, missing buffers, clock gaps, deadline misses, xruns or changed links. Each frame carried 15 channels. A clock-indexed deterministic payload distinguishes each channel. Full-scale impulse markers recur every 4,096 samples. The separate receiver checks the direct signal or the declared A matrix with coefficient −0.5, unity gain and trim, wet path enabled. No initial ramp samples are scored. Each processed run replaces all plans once while playing, then checks one retirement per rack.

Callback figures in microseconds take the largest per-node value for each column across processing nodes, or both endpoints for direct. Headroom compares the largest measured callback with one full period. The timer includes buffer transfers, DSP, and most instrumentation. It excludes scheduling wait and does not establish whole-graph capacity.

| Frames | Placement | Frames captured per channel | p50 | p95 | p99 | Max | Headroom |
| ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,024 | Direct | 2,884,608 | 26.52 | 46.92 | 56.33 | 1,437.08 | 93.26% |
| 1,024 | One process | 2,883,584 | 42.51 | 81.94 | 91.42 | 507.19 | 97.62% |
| 1,024 | Children | 2,884,608 | 34.45 | 54.52 | 76.84 | 1,106.31 | 94.81% |
| 256 | Direct | 2,883,840 | 6.63 | 14.18 | 24.23 | 2,068.01 | 61.22% |
| 256 | One process | 2,883,840 | 8.92 | 16.50 | 24.78 | 115.55 | 97.83% |
| 256 | Children | 2,883,840 | 10.83 | 21.94 | 26.53 | 468.34 | 91.22% |
| 128 | Children, exploratory | 483,968 | 3.77 | 6.06 | 6.70 | 45.68 | 98.29% |
| 64 | Children, exploratory | 483,840 | 2.19 | 2.73 | 5.40 | 34.72 | 97.40% |

The required runs each exceeded 2,880,000 frames over 60 s. Exploratory runs exceeded 480,000 over 10 s. The direct 1,024 case was repeated after buffer preflight changes. Both passed. The table uses the repeat. Shorter runs have fewer opportunities for rare scheduling delays.

| Frames | Placement | Rack CPU % | Rack RSS KiB | Total CPU % | Total RSS KiB |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1,024 | Direct | — | — | 0.417 | 28,684 |
| 1,024 | One process | 1.947 | 14,684 | 2.297 | 45,372 |
| 1,024 | Children | 1.515 | 60,048 | 1.915 | 91,396 |
| 256 | Direct | — | — | 0.649 | 28,992 |
| 256 | One process | 2.213 | 14,732 | 2.929 | 45,468 |
| 256 | Children | 2.614 | 60,200 | 3.362 | 91,636 |
| 128 | Children | 2.681 | 59,760 | 3.872 | 91,000 |
| 64 | Children | 3.075 | 59,568 | 4.860 | 90,896 |

CPU uses /proc tick deltas as a percentage of one core. RSS is an end-of-run snapshot and counts shared mappings repeatedly. Totals cover the private daemon, signal endpoints and hosts, excluding Python, the MIDI fixture and one-shot tools. For this simple nine-rack workload propose investigating regressions above 80 MiB summed rack RSS, 5% of one core for rack processing or 25% of a required period for one rack callback. These are monitoring proposals only. No plugin or maximum-width admission limit follows from this test.

## R04 · Latency

[Marker arrivals and timestamps](M3-slice-B/latency.jsonl) cover 100 impulses per path per placement and quantum. One source fans out to four independent receivers through direct, one-rack, serial two-rack and parallel one-rack paths. The receiver matches each marker to the expected source frame. All 1,600 measurements returned **0 samples** for first arrival delay, median, p95 and maximum. Maximum skew between parallel branches was 0 samples. All active links were synchronous. ProcessLatency was empty and advertised port latency bounds were zero. This agrees with [PipeWire latency accounting](https://docs.pipewire.org/page_latency.html). The separate churn anomaly above prevents a general guarantee.

Wall-clock time still elapses between callbacks. The table shows median / p95 / max in microseconds from source callback entry to receiver callback entry for 100 common marker blocks using CLOCK_MONOTONIC. This includes transport and scheduling. It excludes converters and hardware.

| Placement and frames | Direct | One | Serial | Parallel |
| --- | --- | --- | --- | --- |
| One process 1,024 | 13.95 / 25.07 / 441.27 | 43.80 / 70.09 / 1,180.84 | 65.95 / 234.19 / 1,580.79 | 46.45 / 505.21 / 1,576.54 |
| Children 1,024 | 10.66 / 20.61 / 26.43 | 45.87 / 53.11 / 77.88 | 48.99 / 83.03 / 169.12 | 41.30 / 51.21 / 90.83 |
| One process 256 | 8.61 / 18.86 / 19.72 | 25.72 / 36.82 / 49.45 | 39.74 / 54.46 / 60.88 | 31.19 / 43.41 / 50.13 |
| Children 256 | 7.46 / 18.17 / 20.62 | 29.15 / 34.14 / 35.78 | 36.85 / 52.86 / 54.31 | 28.33 / 43.12 / 45.09 |

## Buffer ownership and failure handling

[Fault and retirement evidence](M3-slice-B/faults.jsonl) covers a live quantum change from 1,024 to 256 with correct output after negotiation. A forced change from 48 to 44.1 kHz latched silence. A fresh 44.1 kHz worker restored correct processing at 256 frames. Missing-input injection and a 2,049-frame request were injected at the bridge without accessing invalid memory. Both remained silent after removing the injection. The three cases captured 20,480, 20,736 and 18,944 silent frames per channel for missing input, oversize and changed rate respectively. No automatic bypass despite configured dry maps. These tests score settled windows after the change, not every transition sample. Swapping channels, erasing one block and shifting by one sample produced 3,580, 512 and 3,578 detected differences respectively.

The [adapter](../../tests/m3/host.c) preflights output buffers, copies bounded input planes before returning them and writes separate initialized outputs. Its [Rust bridge](../../tests/m3/bridge.rs) receives exclusive fixed scratch storage and separate owner and audio handles. The host limits each side to 16 channels and 2,048 frames with 256 KiB of audio scratch per node. Each statistics window accepts 65,536 callbacks. The main loop disables recording and invokes a data-loop barrier before reading or clearing counters. Normal teardown deactivates and destroys filters before returning both handles on the creating thread. The test library aborts on panic. Killed processes rely on OS cleanup.

The sanitizer run completed 100 swaps in 25 batches of four. Two retirement slots filled per drain. All 100 plans returned on the creating thread, with zero remaining and no sample errors. No ASan or UBSan findings in instrumented C. The A allocator and thread-tagged drop tests also passed. The sanitizers do not instrument the Rust static library or system PipeWire. The harness checks required buffers during explicitly armed observation windows. Production arming, hardened peer authority and recovery are still open. No unsafe code was added to the application or DSP crate.

## Reproduction and preservation

[Owner instructions](../../tests/m3/README.md#headless-reproduction) include the build, quick check and full headless command. The component commands from [check.sh](../../tests/m3/check.sh) ran individually, including the optional generic-class comparison. Run sequentially for review. The evidence files are JSON Lines with process totals added. Redundant marker arrays are omitted outside latency except on errors. The receiver comparison runs on every sample regardless of marker recording.

[Regression extracts](M3-slice-B/regressions.txt) cover the [M2 commands](M2-slice-D.md#regression-and-reproduction). Locked builds, formatting, strict all-target Clippy and 24 core, 47 GUI, 44 service and 47 all-feature tests passed. The private inventory, observation, temporary patch, canvas, sessions, document, service, managed and audio cases passed on completion. The first canvas attempt under concurrent suites saw fewer than three owned links after the drag sequence. It passed unchanged on three subsequent attempts. No cause established. GUI baseline and dense p95 were 30.08 and 37.72 ms. Existing direct audio control and GUI churn each received 2,885,632 samples with zero signal errors or xruns. The per-node counter addition was exercised again by the direct audio regression. No owner session or production graph was used.

## Changes

- `785e594e` records A acceptance in the charter, README and specification, with the adapter contract in tests/m3/README.md.
- `b837976f` extends tests/m0/server.c and adds the native host, bridge, build and private supervisor under tests/m3.
- `d0d39e4c` adds boundary, signal, latency, fault and ownership measurements with further instrumentation.
- `9b133d31` adds the isolation gate, owner instructions and runner.
- This report, evidence files and status links document the review stop. No changes to the executable, service, session schema, renderer or UI.
