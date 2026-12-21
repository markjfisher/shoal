# D5 · Virtual microphone forwarding and surviving links

**Submitted by owner** · [Driver-dependent monitor latency #5672](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5672) · [Quantum partial restart #5673](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5673). [Owner-relayed replies and prospective implications](D5-targets.md). The questions below describe the original investigation.

21 December 2026 · [Accepted worker behaviour](D5-native.md) · [Native contract](../milestones/D5-native-contract.md)

**Final live acceptance remains failed.** Two distinct PipeWire 1.6.12 mechanisms reproduced with native C filters and no Shoal worker, service, plugin or GUI. Neither requires a change to rack processing.

| Question | Finding | Confidence limit |
|---|---|---|
| Which microphone runs late? | The driving adapter. Its monitor receiver runs before the adapter copies this cycle's input. The follower's receiver runs after the copy. | A repeatable scheduling cost in this topology. The observed port declarations do not explain it. |
| Why did two existing receivers lose a /256 block? | A newly selected driver changed its target from 1,024 to the fixture's forced 256. PipeWire suspended the followers and restarted a subset before both receiver links were ready. | Directly observed in the private build. The installed build and historical captures agree on the externally observable ordering. No general guarantee about every handover follows. |

## 1 · The delay follows the driver

**Smallest reproduction.** One native generator → one `support.null-audio-sink` adapter's `input_FL` → its `capture_FL` monitor → one native receiver. Only two links. No direct branch, competing microphone, worker or midstream driver switch. At 48 kHz /1,024 the generator started on driver 74. The receiver owed source blocks 1–140. The first was zero and the next 139 were bit-exact copies of the preceding block. All 143,360 obligated samples failed the unshifted comparison. There was no timing ambiguity in this case.

Both virtual sources use the same `Audio/Source/Virtual` class, FL/FR positions, DSP adapter, monitor configuration, driver capability and unset priority. The experiments changed attachment or registration order independently. Driver IDs below are local observations only.

| Case | Registration · attachment | Observed behaviour in the scored window |
|---|---|---|
| single | Mic first · Discord alone | Discord drove on 79. One zero block, then 68 previous. |
| pair | Mic first · Mic then Discord | Mic drove on 74. One zero, then 69 previous. Discord delivered 69 current. |
| reverse | Mic first · Discord then Mic | One generator cycle on 79, then 74. Mic delivered one zero and 67 previous. Discord delivered 69 current. |
| swap | Discord first · Mic then Discord | One generator cycle on 79, then 74. **Discord** delivered one zero and 67 previous. Mic delivered 69 current. |
| roles | Mic first · keep Discord connected while adding and removing Mic | Discord on 79 delivered one zero and 21 previous, then 48 current as a follower of 74, then one zero and 22 previous on 79 again. Its link serial stayed unchanged. |

The roles experiment changes signal age on the **same live connection**. A fixed per-sink latency assumption would be wrong. The earlier registered equal-priority adapter won when both were linked here. [Driver insertion](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L786-L804) and [graph collection](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/context.c#L1470-L1550) explain that observation. The unlinked private driver serves as fallback. Registration order is no client contract.

### First difference inside the server

[PipeWire scheduling](https://docs.pipewire.org/page_scheduling.html) describes a driver initiating the graph, then completing after dependent processing. The [null sink](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/support/null-audio-sink.c#L281-L309) requests data. In [node_ready](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L2129-L2217) its ready status was NEED_DATA (1). The HAVE_DATA output pass at cycle start therefore did not run. [Node processing](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L1499-L1543) mixes input, processes the adapter and forwards its output. [The converter](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c#L4063-L4094) copies the monitor from the available input there.

In the first shared monitor cycle of `pair`, both adapters saw the current block's marker. The driving monitor receiver had one pending dependency at reset and the follower monitor receiver had two. Relative to generator callback entry, the driving receiver entered about 1 µs earlier, the follower copied at +15 µs, its receiver entered at +44 µs and the driver copied at +57 µs. The driver could only supply the newly copied output on the next cycle.

Across eight instrumented worker-free captures, **1,069/1,069** matched driving receiver entries preceded the monitor copy and **814/814** follower entries followed it. These diagnostic counts include captured tail cycles beyond the score window. At every matched copy the first input word agreed with the current numbered source marker and the full FL span compared equal across the copy. Full receiver blocks were checked separately. This locates the age change between monitor production and consumption. No persistent extra sample queue inside the converter was observed.

Three return transitions (`reverse`, `swap`, `roles`) also showed a driver-only converter pass with 8,192 samples, first word zero and no corresponding generator cycle. These remain blocked for coverage. They are not 8,192 proven lost frames. The roles trace includes a zero block when Discord resumed driving. No prefix was discarded.

**Declared versus measured latency.** Active FL input and monitor port Latency entries in both directions were zero in quantum, rate and nanosecond units. Node ProcessLatency was empty. No async or feedback link was flagged. [Latency documentation](https://docs.pipewire.org/page_latency.html) describes an extra cycle for async links and a driver-output exception. That rule does not explain these synchronous links. The [converter's latency aggregation](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/audioconvert/audioconvert.c#L1072-L1096) skips monitor ports. The measured one-cycle age is inherent in the observed driving order, **21.333 ms at /1,024 and 5.333 ms at /256**. It remains undeclared here. Whether PipeWire should expose that path latency or schedule this topology differently needs maintainer clarification. There is no evidence that this requires the publication failure previously investigated under #5667.

## 2 · Why the /256 receivers missed a block

**Smallest triggering edit observed.** Begin with generator → direct and generator → witness. Add only generator → Mic input. The omission occurred before attaching the Mic monitor or Discord. Both existing link serials survived. No DSP or shared rack path is needed.

The M3 lab sets `clock.force-quantum` after fixture creation. At /256 the idle adapter still held its initial 1,024 target. [PipeWire configuration](https://docs.pipewire.org/page_man_pipewire_conf_5.html) distinguishes the default quantum. [Graph recalculation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/context.c#L1759-L1784) encounters a changed forced target without an already pending change. [Reconfiguration](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/context.c#L1267-L1284) suspends followers. [Deactivation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-node.c#L279-L300) [detaches link I/O and pauses links](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L1006-L1026). [Reactivation](https://github.com/PipeWire/pipewire/blob/1.6.12/src/pipewire/impl-link.c#L792-L835) requires prepared links and runnable endpoints. The target list for the first cycle included only those already participating.

Times below are µs relative to the first generator callback on 74. Indices are zero-based. No trial changed driver selection.

| /256 case | First block on 74 | First cycle completed | Direct / witness active again | First direct / witness callback | Missing on each |
|---|---:|---:|---:|---:|---:|
| Installed library, original fixture | 98 | +17.6 | +78.9 / +98.6 | +5,358 / +5,380 | 256 frames |
| Instrumented, original fixture | 97 | +15.9 | +67.1 / +93.3 | +5,344 / +5,349 | 256 frames |
| Instrumented, initial quantum 256 | 97 | +34.7 | stayed active | +13.4 / +14.6 | 0 |
| Instrumented gain worker, scheduling only | 97 | +46.4 | +186.8 / +122.5 | +5,377 / +5,352 | 256 frames |

In the instrumented original fixture the policy journal records 1,024 → 256 at fixed 48 kHz on driver 74 and suspension of all three running followers. Links paused at −562 and −561 µs. Driver 74 and generator 129 alone were targets on cycle one. Starting the daemon with `default.clock.quantum = 256` while retaining the same runtime quantum request produced no reconfigure event. Both receivers 132 and 135 were present on cycle one. Both streams matched throughout, **while the driving mic still delivered one zero and 280 previous blocks**. The independent cross-domain coverage checks still block a timing pass.

With the rack present, the generator-to-rack link was active at −272.5 µs. The first target list contained 74, rack 129 and generator 134. The rack entered at +21.4 µs. Neither receiver was in that list. This agrees with the [historical captures](D5-native/captures.tar.xz). In the original /256 gain and mixed cases, the input link was active 260 and 294 µs before the first generator callback, while both receiver links reactivated 78–110 µs after it. The rack entered at +10.5 and +16.5 µs. Blocks 107 and 106 respectively were absent at both receivers. The historical mixed cycle also recorded an incomplete notification, so its completion order cannot be inferred from the gain case.

**Classification.** The configured quantum mismatch is a fixture-specific trigger of upstream suspension and partial restart. It explains why a still-existing link can miss a cycle. No evidence implicates Shoal DSP. A client guarantee of atomic resumption across these links was not established. The exact subset and timing can vary. One comparison at the matched default cannot establish reliability or discharge the original gate.

## Evidence, limits and reproduction

Ten retained private cases at 48 kHz, one capture per condition. Nine worker-free cases used the independent ordinal signal with numbered markers. All nine sources matched all 144,384 required frames each. Every case failed the unshifted oracle. No xrun counter increased. Incomplete driver events on 14 in `swap` and `worker`, ambiguous activations and handoff coverage gaps remain in the scorecards. Linux one-minute load ranged from 0.69 to 2.08. No controlled quiet period or scheduling guarantees are assumed.

An initial worker-free capture attempt failed at collection because no service process existed. The collector now handles that case and the single-sink capture was collected afresh. The supplementary gain worker run accidentally selected the legacy clock-indexed source. All 144,384 source comparisons failed, and offline reconstruction matched the legacy generator exactly. Its PCM verdict remains failed. Only scheduling observations are used. The harness now selects file input for gain, checks its first marker and has an offline argument regression test. The worker exercise was not repeated.

[Replay the archive](../../tests/d5/sinks/replay.py) from the repository root with Python 3.12+ and assertions enabled. These commands use no audio services.

```sh
python -B tests/d5/sinks/test_source.py
python -B tests/d5/sinks/replay.py
python -B tests/d5/identity.py
python -B tests/d5/replay.py
```

[Raw captures](D5-sinks/captures.tar.xz) · [Detailed scorecards](D5-sinks/results.json) · [Replay output](D5-sinks/replay.log). Archive SHA-256 `e83a670f4eaa367099bb6fe977d23a75bef81ca2c2f856441c55fd211835fce6`. Includes compressed float planes, link events, graph snapshots, timestamps and private journals. The [instrumentation](../../tests/d5/sinks/instrument.py) records scalar events in fixed private memory. The [build](../../tests/d5/sinks/build.sh) uses the pinned local 1.6.12 source archive. The [case runner](../../tests/d5/sinks/run.py) uses the verified disposable M0 socket. For a separately authorised fresh reproduction, build with `bash tests/d5/sinks/build.sh` and select one case with `python -B tests/d5/sinks/run.py minimal` or `change`. Existing directories are protected. Signal failure exits nonzero. M0 regression, prior D5 injections and both offline replays passed their reproduction checks.

## Recommended decisions

1. Retain the original forced-quantum transition as a regression. Add the matched-start /256 configuration as a **separate** steady-state control in future D5 work. Neither case can substitute for the other.
2. Ask maintainers separately about driver-monitor latency accounting and the restart of a partial graph after forced quantum reconfiguration. The minimal and roles captures support the first question. The installed and instrumented /256 pair and matched-default control support the second. No issue was polled or filed.
3. Retain the approved worker, unshifted acceptance and safety mute. Keep [every previous failure and outstanding gate](D5-native.md#review-boundary) open. Do not compensate, infer latency from a node name, or enable production playback. No system files, production services, routing or hardware were changed.
