# From patchbay to rack workspace

**Design proposal for owner review · 20 December 2026.** D2 is functionally accepted. These four 1440 × 900 illustrations show proposed interactions. They are neither running builds nor acceptance evidence. [D3 scope and tests](../milestones/M3-D3.md) · [R06 and roadmap](../../PROJECT.md#3-product-requirements)

## One rack, two places to work

Patch devices and applications in **System graph**. Open the rack to work on what happens between its ports. Keep both places in the same window, with the same safety status, editing permission and inspector. The system card stays a routable boundary even while another window is working inside it.

For example, create Game mix, patch Games sink into it, then open Game mix. Select **Review unity map**, verify Left to Left and Right to Right and save the map. Select the Left output trim, adjust to −6 dB and **Save target**. Return to the same cables at the same zoom. The output target is still muted. Even an explicit unmute target cannot lift the private worker's safety mute.

## 1. Create a rack

[![Proposed short form with Stereo chosen](racks/create.png)](racks/create.png)

Keep **+ New rack** in the patchbay. Focus the name. Propose Stereo as the visible default for new racks because the owner's application sinks commonly expose pairs. This choice never enables the separate stereo cable gesture. Choose a preset, check the generated names and create. Stay in the patchbay with the saved definition selected and **Open rack** and activation or start available. Never start a worker, create a cable or populate a matrix on creation.

| Choice | Generated inputs and outputs | Channel metadata |
| --- | --- | --- |
| Mono | Input and Output | Unspecified |
| Stereo | Left and Right on each side | FL and FR on each side |
| Custom | Independent counts, Input 1…N and Output 1…M | Unspecified unless explicitly set |

Direction is visible on the card. Qualify names elsewhere, e.g. “Game mix / Left input”. Custom can be 2×2 without becoming Stereo. Blank and repeated positions remain legal. Labels never imply a channel, stereo partner or processing path.

[![Custom counts and advanced fields for Monitor mix](racks/custom.png)](racks/custom.png)

Custom exposes counts immediately. **Advanced port configuration** reveals optional labels, positions and ordering for any preset. Keep the collapsed summary accurate. In a new draft preserve custom edits when switching back to Custom. Never silently discard edited rows on shrink or preset change. Show what would be lost and let the user cancel. Presets are creation shortcuts, with no new persisted preset identity.

For existing racks **External ports…** opens the D2 editor with the name, port summary and advanced disclosure. Never regenerate existing labels on open, rename, reorder or import. A bound rack allows display edits only. Preserve D2 stop review, incident links, reference checks, exact diff, UUID rules and explicit fresh start. Full identifiers remain in Details.

## 2. Enter and leave

- Double-click the rack header or empty card body. Single-click still selects and inspects. Provide **Open rack** from the selected rack inspector, list entry action and context menu, including stopped definitions without a card. Port, wire and button hits win. A drag, modifier selection or double-click on a port cannot enter a rack.
- Open in place, even in view mode. The **System graph** breadcrumb or Back returns to the prior camera, surviving selection, inspector and unsaved layout. Restore focus by durable identity. Never retarget a recycled live token. Keep the service subscription running. Opening, closing and navigation issue no processing, routing or activation command.
- A stopped rack can expose its saved plan. Missing binding, failure and disconnection stay visible. Disable live adjustments without verified authority. Retain the last view as stale on loss, drop grants and transient authority, and require a fresh snapshot before editing. If removed, explain and return to the system view. No replacement by name.
- Escape first cancels a gesture or draft. Back with an outstanding change offers **Keep editing** or **Discard and leave**. Never save on departure. A pending commit belongs to the manager. Follow its result across navigation, refresh on uncertainty and never replay. Ctrl+S remains layout-only. Text input, Delete, undo and pointer events inside a rack cannot reach hidden patchbay selections.

## 3. Work inside the built-in mixer

[![D3 mixer with a temporary inverted send and unchanged saved target](racks/mixer.png)](racks/mixer.png)

Start directly in the mixer. A matrix gives every source and destination a named place, including an empty rack. A chain of invented processor cards would obscure arbitrary fan-in and require an editor for graph operations the service cannot yet perform. Keep this view as the mixer editor when the workspace gains a graph.

- **Read across** for fan-out. **Read down** for a destination's sources. Select gain, send, trim, mute or bypass to use the same right-hand parameter inspector. The illustrated Right → Left change replaces +0.50 with a temporary −0.25 in the displayed formula. Saved and current values remain visible. The formula describes a target before trim and mute. It measures no samples.
- **+** means no path. An explicit 0.00 is a present path. Add and remove are reviewed plan edits. Show source names, coefficients and actual summation order independently of visual order. Show empty destinations as Silence. Preserve polarity, arbitrary permutations and unnormalised sums. Offer a reviewed identity map only for explicit, unambiguous assignments. For asymmetric or ambiguous layouts ask the user to pick each source or silence. No guessing from adjacency.
- Keep source names and destination headers pinned. Scroll the matrix on both axes with keyboard focus tracking. Put output summaries in their own list so a 3×2 never implies a third output. Select a destination to see its complete ordered sum. Disambiguate duplicate labels with direction and ordinal, with stable IDs in Details. IDs alone drive edits.
- Existing intermediate Gain and Mix stages remain distinct, selectable built-ins. Show their immediate sources and destinations with an ordered stage selector when present. Inspect and edit existing numeric targets in place. Never flatten a loaded plan, alter its stage order or replace it with a unity shortcut. No stage creation or rewiring between processors in D3.
- For an output, show the wet sum, trim, exact mute and current dry choice together. Dry defaults to silence. Before requesting bypass show the exact input or silence and warn that dry skips gain, wet stages and trim. Show mute and the independent safety override beside the request. A failure can never select dry.

## 4. Grow the same workspace

[![Later conceptual graph with parallel equaliser and nested ambience feeding the mixer](racks/future.png)](racks/future.png)

**Future direction only.** The example splits the inputs into two independent paths, then sums them in the same mixer. These are internal plan edges. They have no PipeWire link identity. The external card and its owned routes stay unchanged.

| Milestone | Experience built on D3 | Separate decisions and evidence |
| --- | --- | --- |
| M4 · first host | **Insert processor** at a selected point. Search compatible processors, show actual I/O and review the explicit channel map. Select an instance to reuse the generic parameter inspector. | Re-evaluate LADSPA versus LV2 using owner chain coverage and complexity. Isolated discovery, safe instantiation, sample-rate support, state recall and failure handling need their own tests. |
| M5 · further hosting | Same insertion and inspector. Add supported presets, state and latency details. Offer a floating native editor where proven. | Keep plugin identity separate from instance identity. Preserve opaque per-instance state, missing-instance diagnostics and safety silence. Generic controls remain mandatory. Embedded UI remains optional. |
| M6 · R06 | Open a graph overview with named boundaries, serial insertion, parallel branches and explicit merges. Open Mixer to return to D3's matrix. Expand a child inline or drill down with a breadcrumb. Duplicate into independent instances. | Define template versus instance persistence, migration, cycle and latency rules, internal layout and isolation before implementation. Navigation must never compile, restart or interrupt processing. |

Keep only the current rack identity, selected processor/parameter, view state and validated edit operations as D3 foundations. A future child path can extend the breadcrumb once instance semantics exist. Do not persist a hypothetical nested graph, add empty plugin tabs, expose extra PipeWire nodes or assume a process per internal stage. The independently supervised outer rack remains the unit of external routing.
