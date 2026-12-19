# Managed rack recovery on a private graph · M3 C4

Use three Bash terminals at the repository root. This exercise uses a disposable copy of the C1 studio document, the standard starter without policy and the existing read-only patchbay. The CLI controls the manager. The worker can output only silence. Do not point this workflow at a desktop remote.

## 1. Start the server

In terminal one run the following and leave it open.

```bash
cargo build --locked --release --features gui
./scripts/build-muted-worker
./scripts/start-fixture
```

Copy both printed exports into terminals two and three. Use the new values each time. The standard fixture starts with 22 nodes, 87 ports and 16 links.

## 2. Launch the manager and review the inactive plan

In terminal two use the following functions. The environment changes apply only to the fixture commands. The manager's additional `--edit` flag enables private routing. Omitting it retains [C3 observation mode](rack-workers.md).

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
rack_cli serve-muted "${SHOAL_TEST_SERVER_PID:?paste the PID export}" --edit &
manager=$!
```

Once the manager is listening, define these helpers and review the proposed routes. Each review replaces the previous ticket. Exit 1 from preview is normal for this example because the late endpoint is absent. An edit returning 3 means the graph or manager state changed. Review the current state and decide again. Never repeat a pending operation.

```bash
matrix=c1000000-0000-4000-8000-00000000001e
review() {
    local code=0
    ticket=
    rack_cli rack-preview --json > "$root/review.json" || code=$?
    if (( code > 1 )); then cat "$root/review.json"; return "$code"; fi
    ticket=$(python - "$root/review.json" <<'PY'
import json,sys
s=json.load(open(sys.argv[1]))
def show(*args):
    print(*args,file=sys.stderr)
show(s["service"],"nodes",len(s["nodes"]),"links",len(s["links"]))
for w in s["muted_workers"]:
    show(w["name"],w["state"],"PID",w["pid"],"incident",w["links"],"fault",w["fault"])
for r in s["routes"]:
    show(r["intent"]["key"],r["state"],r["reason"],r["links"])
if s["pending"] or s["fault"] or not s["fixture_routing"]:
    sys.exit("Inspect pending operation, storage or launch mode before editing")
print(s["expect"])
PY
    )
}
action() { rack_cli "$@" --edit --expect "${ticket:?run review first}"; }
review
```

Expect three stopped racks. Inspect the full document and planned endpoints in `$root/review.json`. The manager will leave the external App0 → Games link alone. The enabled new routes are Games → Recorder (`record-left`), App0 → Matrix (`feed`) and Matrix → Recorder (`mix`). The right leg is paused.

## 3. Observe activation

In terminal three retain the normal Wayland environment and run

```bash
target/release/shoal --remote "${SHOAL_TEST_SOCKET:?paste the private socket export}" --gui
```

Leave the patchbay read-only. In terminal two run

```bash
action activate
```

Use **Fit all**, then search for **Matrix** or select the node and drag it between App0 and Games to highlight the connected cables. Once registration and patching finish, run

```bash
review
```

Look for [25 nodes, 98 ports and 19 links](reports/M3-C4/managed.png). All three workers should be bound. The CLI shows service ownership for the three new links and external ownership for `existing`. Note the Matrix PID and the serial of `record-left`. Canvas labels can be clipped. The preview includes full machine keys, binding tokens and serials.

## 4. Pause one route and remove its rack

In terminal two run

```bash
action pause mix
review
```

Pause inhibits repair and retains the present cable. Expect 19 links. Inspect the incident list first. The release flag acknowledges the loss of every connection on Matrix, including any external links attached to its disappearing ports.

```bash
action rack-stop "$matrix" --release
```

After [Matrix disappears](reports/M3-C4/stopped.png) expect 24 nodes, 93 ports and 17 links. Voice and Stereo remain present. Inspect the retained intentions.

```bash
review
```

Expect `feed` waiting and `mix` paused. The unaffected Games → Recorder link keeps its serial.

## 5. Restart explicitly and check selective restoration

```bash
action rack-restart "$matrix"
```

Wait for [25 nodes, 98 ports and 18 links](reports/M3-C4/restored.png), then run

```bash
review
```

Matrix should have a new PID and fresh serials. Numeric IDs can repeat. Only `feed` should have returned. Close and reopen the patchbay if desired. The workers and links belong to the manager. To re-enable the paused output deliberately, run

```bash
action resume mix
```

Once the 19th cable appears, review again. External removal while the endpoints remain present produces a persistent divergence pause and requires the same explicit Resume. The automated fixture tests exercise that case and real worker crashes.

## 6. Finish

```bash
review
action stop --release
wait "$manager"
```

Expect the original 22 nodes, 87 ports and 16 links. Close the patchbay, then Ctrl+C in terminal one. The starter removes the disposable session, backups and runtime state.
