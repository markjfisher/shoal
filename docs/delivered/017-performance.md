# 017 · Performance monitoring

31 December 2026 · R04, R10, R12 · [Operating guide](../productionizing/owner.md#performance) · [Roadmap](../roadmap.md)

**Ready for desktop review between Studio Capacity Stages 3 and 4.** Stage 3 desktop acceptance remains open.

The original panel sampled during graph rendering, discarded its history when hidden and could acquire a dedicated high-frequency level feed. The new deferred native viewport shares the GUI session's one-second sampler. It reuses current level reports where available. Otherwise the managed GUI can issue one read-only timing request per tick for running workers. This projects existing counters under the same freshness, service, sequence and generation checks. Use matching GUI and service builds. No additional audio callbacks, stored session fields or continuous disk writes.

The sampler keeps at most 901 samples and 2,048 events over 15 minutes. A pause holds a bounded snapshot by reference, so even a long pause leaves the display intact. One CSV writer can hold a second snapshot. Rendering keeps every sampled vertex even at subpixel spacing. CPU still uses up to five intervals of smoothing. A one-second reading cannot resolve every subsecond spike. The existing worker peak remains available. Automatic events reflect observed changes between samples. A two-second interval or a service or session boundary breaks the line. The existing **Measure path** test remains an explicit action.

## Private checks

A release GUI attached to a private PipeWire server with one bound Voice rack under headless Sway, XWayland disabled, software rendering at 1920 × 1080. Sum of per-thread Linux scheduler runtime over eight seconds per condition after settling, as percent of one logical CPU. Figures are whole processes. The worker was idle in these comparisons.

| View | Performance | GUI | Manager | Worker |
| --- | --- | ---: | ---: | ---: |
| System graph | Closed | 0.015 | 0.648 | 0.067 |
| System graph | Live, 880 × 610 | 0.996 | 0.656 | 0.067 |
| System graph | Paused | 0.016 | 0.822 | 0.075 |
| Rack processors | Live, resized | 50.096 | 0.710 | 0.061 |
| Rack processors | Closed | 47.942 | 0.872 | 0.081 |
| System graph | Reopened, resized | 0.794 | 0.693 | 0.065 |

The first paused run cost 0.976% GUI CPU. Suppressing periodic chart repaints while paused reduced this to 0.016%. The rack view itself was expensive under software rendering. These short observations include scheduling noise and some concurrent build activity. Repeat with desktop acceleration and the Stage 4 workload before attributing small changes to DSP. Keep monitor size and visibility consistent across comparisons.

Verified native window creation, movement, resizing, rack navigation, close and reopen with retained width, history and pause marker. A separate synthetic signal check displayed worker peak and buffer timing. Regression tests cover full-window peak retention at narrow and wide sizes, frozen history during eviction, clear, bounded markers, sampling gaps, identity boundaries, escaped CSV fields, missing values and both clocks. A private chooser stub confirmed CSV export from the paused window included both markers and later live samples. Desktop chooser interaction, compositor placement and actual studio overhead remain for owner review.
