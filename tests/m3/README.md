# Private rack experiment

M3 B only. No service integration. Do not launch the helpers directly.

## Adapter proposal and safety contract

The pinned pipewire 0.10.1 bindings have no filter module. Use a test-only
C host for the [native filter API](https://docs.pipewire.org/group__pw__filter.html)
and a narrow Rust static library compiled separately from the application.
Keep the safe DSP crate unchanged. Do not ship this adapter with Shoal.

- One main-loop owner creates ports and two separate boxed handles per rack.
  The control handle stays on the main thread. A single non-reentrant process
  callback gets exclusive access to the render handle. No borrowed Rust
  reference survives its ABI call. All Rust entry points use the C ABI and
  the harness builds with panic abort. An unexpected panic terminates the
  process. It cannot unwind into PipeWire or trigger dry fallback.
- Each C endpoint owns a fixed, aligned, initialized planar scratch block.
  Copy from dequeued mapped input into scratch before recycling. Write
  separate output scratch before copying to the checked output buffers.
  Never create Rust references to foreign audio mappings, retain addresses
  across callbacks or assume distinct PipeWire buffers do not alias.
  Bound frame counts, channel counts, offsets and mapped byte lengths.
  Missing required data invalidates the rack. Disconnected channels are
  declared explicitly. A stopped or failed render cannot reuse old output.
- The control side polls retirement and destroys retired objects. Disconnect
  and destroy filters, quiesce the data loop and only then free both handles
  exactly once on the creating thread. Forced termination relies on process
  cleanup. Keep monitoring and statistics reads separate from RT writes.
- Validate the private core and child bindings before any links. Use only
  synthetic signals. No external socket listener or desktop policy changes.
