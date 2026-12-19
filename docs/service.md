# Trying the routing service on a private server

Use two terminals in the repository root. This procedure uses the test server and a disposable session directory. It requires the [M0 fixture dependencies](../README.md), a normal user runtime directory and no GUI. Leave the first terminal running.

```sh
./scripts/start-fixture
```

In a fresh second terminal paste **only the printed export SHOAL_TEST_SOCKET line**. Use the private absolute path printed for this run. Build the headless binary and preview the sample.

```bash
cargo build --locked --release --features service
review=$(mktemp -d)
export XDG_DATA_HOME="$review/data" XDG_STATE_HOME="$review/state"
binary="$PWD/target/release/shoal"
"$binary" --validate tests/m2/sessions/v1.json
"$binary" --remote "${SHOAL_TEST_SOCKET:?copy the private fixture export first}" --dry-run tests/m2/sessions/v1.json
```

Expect exit 1 for the unresolved late endpoint. Neither command creates links. Import once and start the service in the background.

```bash
"$binary" --import tests/m2/sessions/v1.json studio
shoal_review() { "$binary" --remote "$SHOAL_TEST_SOCKET" --session studio "$@"; }
"$binary" --remote "$SHOAL_TEST_SOCKET" --session studio serve &
manager_pid=$!
shoal_review status
```

Repeat `shoal_review status` if the service is still starting. Wait for Live and review all four routes. The original 16 links should still be present. The application already feeds Games on `existing`, `record-left` proposes Games monitor_FL to Recorder playback_FL, `record-right` is paused and `late-arrival` is waiting. For more detail use `shoal_review explain record-left` or `shoal_review status --json`.

**Run edits individually.** Replace TOKEN with the value printed after `--expect` in the latest reviewed status. Get a fresh status after every edit or rejection. A stale token is safe to discard. Review the changes before issuing another command.

```bash
shoal_review activate --expect TOKEN
shoal_review status
shoal_review explain record-left
```

Wait for `pending` to clear and check for 17 links, one service-owned. Status can still exit 1 because the late endpoint is missing. Try the following in order, reviewing each intermediate status.

| Command after `shoal_review` | Expected effect |
| --- | --- |
| `pause record-left --expect TOKEN` | Persist the pause and leave the live link intact. |
| `resume record-left --expect TOKEN` | Re-arm without duplicating it. |
| `forget existing --expect TOKEN` | Remove the application's routing intention. Its external link stays. |
| `forget record-left --expect TOKEN` | Refuse to release a live owned link without explicit acknowledgement. |
| `forget record-left --release --expect TOKEN` | Save removal, then release and verify the exact link. Expect the original 16 links. |
| `stop --expect TOKEN` | Shut down normally. Run `wait "$manager_pid"` in the same shell. |

To test persistence, repeat the background `serve` line and PID assignment without importing again. Check the forgotten routes stay gone, review and activate again, then stop as above. Stop the fixture with Ctrl+C in terminal one. The review directory printed by `echo "$review"` holds the disposable data. Close the second shell to revert the temporary XDG variables.

## Command and IPC reference

Use `shoal --remote /absolute/socket --session NAME OPERATION`. Only `serve` starts a manager. It runs in the foreground unless backgrounded by the shell. Every start requires a fresh preview and activation. Use `stop` for an orderly shutdown. Killing the process can drop its links and cause durable review pauses at next startup.

- `status`, `explain ID`, `watch` and `result TICKET` inspect state. Watch streams numbered full snapshots. On disconnect or a sequence gap, read a fresh status and restart watch. A timeout leaves the outcome uncertain. Inspect the result and topology before any new edit.
- `activate`, `pause ID`, `resume ID`, `forget ID [--release]`, `add 'JSON_ARRAY'` and `stop` require `--expect TOKEN`. The issued token binds instance, generation, observation, session revision and sequence. Use that request token with `result`. Activation and resume acknowledge scheduling. Check individual routes and any pending request ID for the actual outcome. Even a successful result lookup can describe a failed operation.
- Add accepts enabled audio routes referencing existing session node keys. An example argument for the sample is `'[{"key":"new","output":{"node":"app","port":"monitor_FR","channel":"FR","media":"audio"},"input":{"node":"record","port":"playback_FR","channel":"FR","media":"audio"},"paused":null}]'`. Supply one route or an explicit unambiguous FL then FR pair. A pair uses stereo rollback. Each confirmed route remains independent.
- Append `--json` to client commands, `--validate FILE` or `--remote PATH --dry-run FILE`. Offline `--import FILE NAME` and `--export NAME FILE` retain their existing interface.

| Exit | Client meaning |
| --- | --- |
| 0 | Successful inspection or accepted request. Check for observed confirmation. |
| 1 | Unresolved plan or unknown result, including eviction or restart. |
| 2 | Invalid or unsafe request. |
| 3 | Stale, replayed, busy or discontinuous state. Refresh. |
| 4 | Unavailable service, transport failure or frozen state. Inspect diagnostics. |

The socket and exclusive remote lock live under private `$XDG_RUNTIME_DIR/shoal` and use the canonical remote path to derive their names. Both sides check the effective UID via Linux peer credentials. This trusts programs running as the same user. The named document also has an exclusive writer lock. Keep a standalone GUI on a different document during service use.

Protocol v1 uses newline-delimited UTF-8 JSON over a Unix stream, one request per connection. Example status request with an illustrative remote path

```json
{"version":1,"remote":"/absolute/canonical/socket","session":"studio","op":"status","argument":null,"expect":null,"release":false}
```

Replies carry `version` and `code`. Status includes the service instance, session UUID and revision, generation, observation, sequence, expectation token, phase, pending work, fault, submissions, limits, nodes, links and route diagnostics. Use `explain` for selectors and compare endpoint tokens, link serials and ownership with observed state. Runtime IDs alone are insufficient. Frames are capped at 4 MiB with 2 s socket I/O timeouts, 12 clients, six watchers, eight queued requests, one outstanding worker operation and 128 recent results. Results expire on restart. Never replay an unknown operation automatically.

## Attached clients

The [managed GUI](managed.md) subscribes with the v1 `canvas` operation. It follows the watch sequence rules and adds the committed document, graph projection, selector evidence and latest operation summary to status. The projection travels only to attached clients. The GUI sends `patch` with the exact reviewed plan, `manage` for an explicit external match, or `layout` for an explicit section-checked save. Each uses the same revision and instance guards as CLI edits. The authority validates the full proposal again. A result lookup now also carries a machine-readable `outcome` of `pending`, `complete`, `failed` or `unknown`. Inspection and reconnect grant no local edit permission.

## CLI usability backlog

Recorded at Slice C acceptance, 19 December 2026. A build without the service feature returns generic usage for service commands. In a future CLI pass detect these commands and explicitly recommend rebuilding with `cargo build --locked --release --features service`. Verify both feature configurations.
