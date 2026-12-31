# Inspecting the muted native workers · M3 C3

Use Bash in three terminals at the repository root. Use the same fixture exports in terminals two and three. The manager can publish native filters on the private M0 server only. It cannot create audio links, apply DSP, unmute, save changes or restore routes. The session is a disposable copy. No desktop PipeWire or WirePlumber configuration changes are needed.

## Terminal one · Build and start the private server

Use the [usual build and fixture prerequisites](walkthroughs.md#build-and-test) and a C compiler with libpipewire headers. The GUI feature includes the headless service. The helper is a separate executable next to Shoal. These examples assume the default Cargo target directory.

```bash
cargo build --locked --release --features gui
./scripts/build-muted-worker
./scripts/start-fixture
```

Leave this terminal open. Copy both printed export lines for SHOAL_TEST_SOCKET and SHOAL_TEST_SERVER_PID. Each fixture restart has a new directory and PID. Never substitute a desktop socket.

## Terminal two · Preview the session

Paste the exports, then run the block below. It sets XDG paths only for the commands in the function. This keeps the copy, locks, socket and state in the fixture directory.

```bash
root=$(dirname "${SHOAL_TEST_SOCKET:?paste both exports first}")
fixture_shoal() {
    XDG_RUNTIME_DIR="$root" XDG_DATA_HOME="$root/data" XDG_STATE_HOME="$root" \
      target/release/shoal "$@"
}
rack_cli() {
    fixture_shoal --remote "$SHOAL_TEST_SOCKET" --session review "$@"
}
fixture_shoal --import tests/m3/sessions/studio.json review
rack_cli serve-muted "${SHOAL_TEST_SERVER_PID:?paste the server PID export}" &
manager=$!
```

Wait for the service to start. These functions retain the expectation from the last explicit preview. Exit 1 is expected because the studio example contains unresolved routing intentions. A stale preview exits 3. Review again before submitting a fresh command. Never blindly repeat an edit.

```bash
review_racks() {
    local code=0
    ticket=
    rack_cli rack-preview --json > "$root/preview.json" || code=$?
    if (( code > 1 )); then cat "$root/preview.json"; return "$code"; fi
    python - "$root/preview.json" <<'PY'
import json, sys
v = json.load(open(sys.argv[1]))
for r in v["muted_workers"]:
    print(r["name"], r["id"], r["state"], "PID", r["pid"],
          "incident links", r["links"], "fault", r["fault"])
    for key, token, serial in (r["binding"] or {}).get("ports", []):
        print("  ", key, "global", token["id"], "serial", serial)
print(*v["plan"], sep="\n")
PY
    ticket=$(python -c 'import json,sys; print(json.load(open(sys.argv[1]))["expect"])' "$root/preview.json")
}
rack_action() { rack_cli "$@" --edit --expect "${ticket:?run review_racks first}"; }
review_racks
```

Expect Voice, Stereo and Matrix stopped. The saved configuration describes 1×1, 2×2 and 3×2 filters. It can contain committed gain, mute or bypass targets. The helper has only a zero-output path.

## Terminal three · Open the existing read-only patchbay

Paste the same fixture exports in a normal graphical terminal. Keep the desktop XDG and Wayland environment in this terminal. Leave patching disabled.

```bash
target/release/shoal --remote "${SHOAL_TEST_SOCKET:?paste the private socket export}" --gui
```

The standard starter has 22 nodes, 87 ports and 16 links. Keep this window open. In terminal two run the following after reviewing the preview.

```bash
rack_action activate
```

Once the workers have registered, inspect them in terminal two.

```bash
review_racks
```

Look for three **bound** workers with different PIDs, 11 verified ports and no incident links. A successful start request only confirms child creation. Binding is asynchronous. If you see starting, run the preview again. If an error is reported, preserve the status before proceeding. The routing service stays inactive throughout.

In the patchbay use **Fit all** and search for **Shoal**. Look among the unlinked nodes for the three muted filters. Zoom in and select a node or port to inspect it. The canvas clips long machine names. Match the inspector's global ID with the full UUID and serial in the preview. Machine names use port- followed by the UUID without hyphens. Inputs are on the left and outputs on the right.

| Filter | Inputs | Outputs |
| --- | --- | --- |
| Voice | One unlabelled channel | One unlabelled channel |
| Stereo | FL, FR | FL, FR |
| Matrix | AUX0, AUX0, unlabelled | Two unlabelled channels |

The two AUX0 ports have distinct keys. Expect **25 nodes, 98 ports and the original 16 links**. Idle or suspended is normal. Closing the GUI leaves the manager and workers alive. [Read-only screenshot](reports/M3-C3/muted.png) uses the automated audio fixture, which adds one synthetic driver and omits the starter's 16 initial links.

## Stop and explicitly recreate Voice

In terminal two, use a current preview with no incident links. If the graph changed, inspect again. Never acknowledge losing external connections without reviewing them.

```bash
voice=c1000000-0000-4000-8000-00000000000a
rack_action rack-stop "$voice"
```

After Voice disappears from the patchbay, run the following. The other two workers and their port identities should remain.

```bash
review_racks
rack_action rack-restart "$voice"
```

Review again after registration. Voice has a new PID and fresh live identities. A numeric global ID may repeat. The durable port UUIDs stay the same. A quarantined worker also requires an explicit rack-restart. Repeated activate never retries failed workers.

## Finish

Review the final incident links before shutdown. The release flag acknowledges that stopping the workers removes their ports and any links attached to them. The manager never releases external proxies directly.

```bash
review_racks
rack_action stop --release
wait "$manager"
```

The patchbay should return to its original topology. Close it, then stop the fixture in terminal one with Ctrl+C. This removes the temporary directory. If the private server exits first, the muted manager exits and retires its children. A new run requires fresh exports and a new explicit preview.
