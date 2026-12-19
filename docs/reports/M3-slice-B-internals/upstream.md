# Draft issue · Synchronous pw_filter can retain a one-block backlog when an output becomes usable during processing

**Status** Original draft preserved for reference. The owner submitted [PipeWire issue #5667](https://gitlab.freedesktop.org/pipewire/pipewire/-/work_items/5667).

## Environment

PipeWire 1.6.12 on Linux x86-64, 48 kHz, 256 frames, synthetic support.node.driver, native pw_filter clients in separate processes, mono F32P DSP ports, pw_filter_get_dsp_buffer, normal output tee. No session manager, application processing library or custom buffer dequeue logic is required. The live capture used passive source instrumentation. The offline reduction compiles pristine 1.6.12 filter.c and impl-port.c.

## Expected and observed

Synchronous links report zero latency. From the first receiver callback we expect the producer's current clock-indexed block. In one captured start all 108 receiver blocks exactly matched the previous producer block. No reported xrun or reversed callback ordering explained this. A matched start where the producer also led the receiver by one cycle stayed current.

## Reproduction

Extract the diagnostic bundle. See tests/m3/internal/README.md for dependencies. From the bundle root run

```sh
tests/m3/internal/build.sh
tests/m3/internal/replay.sh
```

The build stays in target/pw-lab. The replay needs no running daemon. Early registration produces zero incorrect samples and an empty output queue. Both mid-callback binding with late registration and pre-bound I/O with late registration produce 27,648 incorrect samples, all exactly one block old, with one block queued. The command exits 1 on incorrect output. This reduction supplies the observed interleavings deterministically. It uses the actual filter and tee functions with a simulated single consumer.

The live case starts a native filter input before completing its output path on an already running graph. Activation timing is intermittent. One of 36 private graph starts failed. The raw pair is in docs/reports/M3-slice-B-internals/matched.tar.xz. The included compare.py checks every delivered plane with the corresponding transfer and mixer input.

## Observed ordering

1. In the failing producer, the first output scan saw no I/O. The output was bound before the DSP helper returned buffer 0 to the queue. The filter popped 0 and marked the local I/O HAVE_DATA.
2. Registration in rt.output_mix via do_add_port occurred 2.364 µs after that publication and after the first processing pass. The normal tee did not run on that block.
3. On the following cycle impl_node_process found HAVE_DATA still set. The client queued 1, the filter skipped publication and the tee delivered 0. Each later cycle queued a new block behind the preceding one. Mixer inputs matched tee IDs and the actual samples confirmed the delay.
4. In the aligned producer do_add_port ran before the first process call. The normal tee returned its local I/O to NEED_DATA before the peer was attached. The first receiver callback got buffer 1, the current block. Peer attachment followed first publication in both cases.

## Questions for maintainers

Can negotiate_mixer_buffers expose the output buffers and I/O before the RT loop has installed the forwarding stage? Could the transition be serialized at the data-loop boundary so a publishable output is serviced in the same pass? Is there a supported client readiness signal or lifecycle sequence that avoids the window for live output attachment?

We would like to preserve legitimate outstanding data, reliable-port semantics and existing links. We have no proposed unconditional flush or latency adjustment. The result has not been checked against other releases.
