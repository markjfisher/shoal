# Public qualification and PipeWire issues

Owner deliveries are tracked in the [delivery log](delivered/README.md). Recovery after a server restart and continuous audio during a driver or clock change have different acceptance criteria.

Owner acceptance does not close public D5. Retain the [daily review](reports/installed-daily.md), [interrupted session recovery](reports/transparent-recovery.md), [setup-cycle anomaly](reports/installed-headroom.md), [native continuity results](reports/D5-native.md), [driver-dependent monitor latency and partial restart](reports/D5-sinks.md) and [upstream findings](reports/D5-targets.md). Driver continuity, shared scheduling under worker stalls and comparable hardware measurements remain separate from recovering after server loss. No timed trial, upstream polling or general qualification campaign is scheduled.

| Investigation | Record |
| --- | --- |
| Target registration and activation | [Registration](upstream/target-registration.md) |
| Driver-dependent monitor delay | [Monitor latency](upstream/driver-monitor-latency.md) |
| Partial restart during quantum changes | [Quantum restart](upstream/quantum-partial-restart.md) |
| Deferred accelerated desktop workload | [Original D4 comparison](history/ui-review.md#hardware-accelerated-meter-performance--d3c-and-d4-acceptance) |
