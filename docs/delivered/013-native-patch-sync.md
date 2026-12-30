# 013 · Native patch synchronisation and recovery

30 December 2026 · R07, R08, R10–R12 · [Design](../design/native-patch-sync.md) · Owner accepted all three phases

- [Phase 1](../design/native-patch-phase1.md) added capture diagnostics and headless fresh-instance verification with full probing when needed.
- [Phase 2](../design/native-patch-phase2.md) lets eligible live VST3 instrument workers acknowledge controls while the service verifies a complete snapshot independently. The owner confirmed responsive Pigments volume and macro edits, browsing, unrelated rack editing, editor closure and verified restart. The [fractional switch correction](../design/pigments-parameters.md#compatibility-fix) was also accepted.
- [Phase 3](../design/native-patch-phase3.md) added durable, explicitly recoverable pending changes. The owner interrupted Pigments edits and confirmed verified-only startup, recovery and discard on the desktop. Sessions and exports retain their established format.

The service capability remains opt-in with `SHOAL_LIVE_PATCH=1`. Other cases retain synchronous verification. See the [default review and separate Surge XT findings](../design/session-capacity.md#default-review).
