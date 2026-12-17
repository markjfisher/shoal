# Shoal

A PipeWire-native modular audio patchbay, plugin host and effects rack manager for Linux.

**M0 implements read-only inventory only.** See the [charter](PROJECT.md), [discovery](docs/discovery.md), [M0 specification](docs/milestones/M0.md) and [acceptance report](docs/reports/M0.md).

## Build and test

Use stable Rust on Arch x86-64 with a C compiler, libclang, pkg-config and PipeWire/SPA headers. The isolated acceptance suite also needs Python 3, GNU stdbuf, pw-dump, pw-link, pw-mididump and an executable temporary directory under /tmp. Run from the repository root without elevated privileges.

```sh
cargo build --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python tests/m0/check.py
```

The last command builds a disposable server, verifies its private socket and process identity, creates synthetic topology, runs the CLI and reference tools against that server, then tears it down. No desktop audio session is needed. Only the fixture controller changes the private graph.

## Inventory CLI

For an isolated server, supply the absolute Unix socket path explicitly. The CLI has no implicit default or reconnect. Example invocations assume the test server is already running and `SHOAL_TEST_SOCKET` names its socket.

```sh
target/debug/shoal --remote "$SHOAL_TEST_SOCKET"
target/debug/shoal --remote "$SHOAL_TEST_SOCKET" --watch 5
```

The first form emits one JSON line. Watch accepts 1–3600 seconds from first snapshot and emits full replacement snapshots on change. Read stdout continuously. The last line is the final reduced view on successful exit. Changes within a dispatch may coalesce. Diagnostics go to stderr. A nonzero exit invalidates reliance on the stream as current.

Schema 1 includes a process-local connection generation (1 for the single connection), sequence starting at 0, completeness and objects sorted by global ID. Permissions are native PipeWire bit masks. Port `local_id` is separate from the global ID used by links. Unknown optional fields are null. Media classification uses `format.dsp` evidence, with the original format retained. No IDs are persistent. Completeness covers visible Device, Node, Port and Link records at the observed sync boundary. It cannot establish visibility of objects hidden by server policy.
