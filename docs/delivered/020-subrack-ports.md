# 020 · Subrack creation and port editing

31 December 2026 · R03, R04, R06, R09 · [Universal rack ports](018-universal-racks.md) · [Operating guide](../productionizing/owner.md#managing-rack-ports) · [Roadmap](../roadmap.md)

**Ready for desktop review.** The narrow Inspector previously wrapped port actions onto separate lines and gave creation the same heading as an existing rack edit.

## Behaviour

**+ Rack** highlights while **New subrack** is open. The breadcrumb still identifies the current graph. **+ Plugin** has the same resting style as the other creation actions. The Inspector remains in place.

Creation and editing share the outer rack's dialog layout, name field and port rows. A new subrack starts with one disconnected input and output. Cancel and Escape discard the draft. Applying a name and port change together produces one undoable graph edit and keeps the current graph open.

The dialog shows internal and parent connections and flags connected pins before removal. Existing identity remapping and timing validation still apply. Subracks inherit MIDI and expose audio pins only to their immediate parent. This adds no mixer, worker, published ports or session format change.

## Private verification

- The graphical test in `tests/m6/subrack.py` exercised cancellation, named creation, renaming and adding stereo inputs from inside the child, blocked removal of a connected port, visibility in the parent, Escape from the Inspector action and undo. Screenshots were reviewed under isolated Sway with private PipeWire.
- The production test suite passed, including boundary remapping and atomic rejection checks. Eleven tests were ignored. Production Clippy passed with warnings denied.

Desktop acceptance remains open. Try adding a named subrack to Pads and editing its pins from both graphs.
