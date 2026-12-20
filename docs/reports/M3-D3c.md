# M3 D3c · Reviewed output maps

[Approved checks](../milestones/M3-D3.md) · [Wayland and CLI transcript](M3-D3c/wayland.txt) · Implementation `6788d410`

**D3c functionally accepted by the owner on automated evidence.** D3b accepted by the owner. D3c changes durable intent on the verified private manager. The native helper stays silent, with no parameter or map dispatch. Sample evidence belongs to D4 and the outstanding live gates.

## Owner walkthrough

Follow [the private studio launch](../rack-parameters.md) and enable editing. Activate the example and open Matrix. Select **Edit output map…** in the inspector.

1. On Main mix, add Aux A and Program. Adjust a new coefficient by dragging its number or clicking and typing. Move Program above Aux A. Set Program as the dry source. Switch to Cue mix and add Aux A there too.
2. **Review changes…** shows each changed destination, both sums in evaluation order, both dry paths and unchanged trim, bypass and mute. Try Cancel. Repeat and acknowledge the dry paths, then **Save output map**. Check both destinations in a second window. Existing levels use the D3b inspector. A zero send remains in the sum until explicitly removed.
3. On Voice, remove the existing send, choose Mic in as dry source and review. Saving leaves mute on and bypass off. Request bypass separately in the inspector. Change the dry source back to Silence. Check the warning about active bypass. All these checks remain silent.

[1920×1080 editor](M3-D3c/mix1920.png) · [Review](M3-D3c/review1920.png) · [3840×2160 editor](M3-D3c/mix3840.png) · [Review](M3-D3c/review3840.png) · [Microphone](M3-D3c/dry.png) · [Bypass requested](M3-D3c/bypassed.png). Headless Wayland at compositor scale 1, matching logical and physical output sizes. Application zoom 100% at HD and 120% at 4K.

## Transaction and results

- `rack-map-preview @file` returns the exact before and after and an expectation. Use `rack-map @file --edit --expect TOKEN` on the same session. JSON contains a rack UUID and an outputs array. Each changed output requires its UUID in `output`, the complete ordered `sends` array of source UUID and coefficient pairs, and explicit `dry_input` UUID or null. Only the last reviewed map is retained. Changing the body or expectation invalidates the operation. The GUI previews asynchronously, repeats the check before submission and the manager validates again at dispatch.
- The manager reconstructs a private draft by ID. The wire format excludes stages, port definitions, scalar controls, routes and layout. The existing compiler, aggregate limits, binding or stopped checks, conservative feedback analysis and atomic editor run before publication. A map cannot replace a held adjustment. No worker restart. A later external conflict remains subject to C4 pause and ownership rules.
- The private CLI test compared the entire expected document and previous backup on each save, then reopened it. Empty, unity, asymmetric, cross-channel, split, inverted, ordered sums, zero and removal passed. The maximum 1,024 sends succeeded. 1,025 failed. Duplicate sends, missing sources, invalid dry source, repeated output, invalid or changed existing coefficients, extra mute field, stale review, mismatched body and missing edit permission were rejected.
- Two external links completed a sink monitor loop between review and submission. The old expectation failed. A fresh preview rejected feedback even with mute, zero coefficient and a dry input. Both foreign links survived. A backup-path failure left the complete original document intact and inhibited further review. The GUI test compared service bindings, link identities and route intentions, checked an independent PipeWire audit, and observed no churn. The named mic case retained −6 dB trim. Bypass and requested unmute required separate saves. No claim of live application.

## Reproduce

```bash
cargo build --locked --features gui-qa,service-qa
scripts/build-muted-worker --qa
export SHOAL_SERVICE_CLI="$PWD/target/debug/shoal"
python -Bu tests/m3/d3c.py
```

See the [combined regression record](M3-D4.md#regressions) for both checkpoints. Production, non-silent native tests and upstream polling excluded. The existing [live gates](../milestones/M3-C.md#live-acceptance-held-separately) remain open.
