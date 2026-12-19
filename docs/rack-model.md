# Headless rack walkthrough · M3 C2

Use Bash from the repository root. This exercise uses the real manager, document store and Unix socket with a deterministic control model. The model observes the private graph. It cannot create links, launch filters or produce audio. Model acknowledgements describe simulated control targets. Ordinary `serve` still refuses rack-bearing sessions.

## 1. Start the fixture

In terminal one, build the headless binary and start the [private fixture](../scripts/start-fixture).

```bash
cargo build --locked --release --features service
./scripts/start-fixture
```

In a fresh Bash terminal paste **only the printed export SHOAL_TEST_SOCKET line**. Keep terminal one open. Run the remaining blocks in order in terminal two. The example starts with a single muted rack and no routes, so a healthy status exits zero.

```bash
work=$(mktemp -d)
export XDG_DATA_HOME="$work/data" XDG_STATE_HOME="$work/state"
bin=target/release/shoal
model_cli() {
    "$bin" --remote "${SHOAL_TEST_SOCKET:?copy the private fixture export}" --session review "$@"
}
"$bin" --import tests/m3/sessions/mono.json review
model_start() {
    model_cli serve-model --edit &
    manager=$!
    for attempt in {1..100}; do
        if model_cli status --json > "$work/ready.json"; then return 0; fi
        kill -0 "$manager" || return 1
        sleep 0.05
    done
    echo "Manager unavailable. Inspect $work/ready.json" >&2
    return 1
}
model_start
rack=c1000000-0000-4000-8000-00000000000a
trim='{"address":{"rack":"c1000000-0000-4000-8000-00000000000a","processor":"c1000000-0000-4000-8000-00000000000f","key":"trim"},"values":[-9]}'
```

## 2. Inspect before editing

These helpers retain the expectation from the last snapshot you actually reviewed. A stale request exits 3. Review again before issuing a new request. Never retry a timed-out edit automatically.

```bash
model_review() {
    model_cli status --json > "$work/status.json" || return
    token=$(python -c 'import json,sys; print(json.load(open(sys.argv[1]))["expect"])' "$work/status.json")
    python -c 'import json,sys; s=json.load(open(sys.argv[1])); print("revision",s["revision"]); [print(r["state"],r["committed"]["name"],"trim",r["committed"]["plan"]["outputs"][0]["trim_db"],"adjustment",r["transient"],"generation",r["generation"],"next",r["next"]) for r in s["racks"]]' "$work/status.json"
}
model_edit() { model_cli "$@" --edit --expect "$token"; }
model_cli rack-preview
model_review
model_edit rack-restart "$rack"
model_review
```

If the first inspection races startup, repeat the inspection once the phase is Live. Expect revision 0, trim −6 dB, then a simulated generation. The manager routing state stays inactive. For the full snapshot inspect `$work/status.json`. Binding and audio-applied state are null.

## 3. Try a transient change and an explicit commit

Start a held adjustment. Wait for “Transient held” before running the next block.

```bash
model_edit rack-adjust "$trim" &
adjustment=$!
for attempt in {1..100}; do
    if model_cli status --json | python -c 'import json,sys; sys.exit(json.load(sys.stdin)["racks"][0]["transient"] is None)'; then break; fi
    sleep 0.05
done
```

```bash
model_review
model_edit rack-cancel "$rack"
wait "$adjustment"
model_review
ticket=$token
model_edit rack-commit "$trim"
model_cli result "$ticket"
model_review
"$bin" --export review "$work/saved.json"
```

Expect a temporary target of −9 with the saved trim still −6. Cancel returns to −6 without a revision change. Only the explicit commit advances the revision to 1. The result should be complete and the exported trim −9. Disconnecting the adjustment client also cancels it when the manager detects the closed socket. An accepted commit can report a failed or unknown result. Inspect the fault and committed target before recovery.

## 4. Reopen and exercise guarded removal and creation

```bash
model_edit stop
wait "$manager"
model_start
```

Once the server is ready, inspect again. The saved trim should be −9 and the model stopped. No previous acknowledgement is reused.

```bash
model_review
python -c 'import json,sys; d=json.load(open(sys.argv[1]))["racks"][0]; d["name"]="Voice review"; print(json.dumps(d))' "$work/saved.json" > "$work/voice.json"
model_cli rack-preview "@$work/voice.json"
model_edit rack-edit "@$work/voice.json"
model_review
model_edit rack-remove "$rack"
model_review
model_cli rack-preview "@$work/voice.json"
model_edit rack-create "@$work/voice.json"
model_review
model_edit stop
wait "$manager"
echo "$work"
```

Expect a rename, an empty rack list and a new muted, unrouted definition. Stop the fixture with Ctrl+C in terminal one. Close terminal two to discard its environment overrides. The printed directory contains only disposable review data.

## Command notes

- Omit `--edit` on `serve-model` for a read-only manager. Each model edit also needs client `--edit` and the reviewed `--expect`. Manager shutdown needs client opt-in even on a read-only server. This is deliberate access selection within M2's same-user trust boundary.
- `rack-preview` accepts an optional definition. `rack-create` and `rack-edit` take one definition, inline or via @file. Full replacement requires a stopped model. `rack-stop UUID` clears a transient without deleting anything. `rack-remove UUID` refuses running or referenced racks. Pause and forget retain their M2 storage semantics. Live patching and routing activation are disabled.
- Parameter addresses use a rack UUID, processor UUID and key. Use gain, trim, mute, bypass or a send key such as `{"send":"SOURCE_UUID"}`. Values are numbers or booleans as appropriate. Commit takes one value. Adjust takes 1–256 continuous values, validates each and holds the last until commit at that address, cancel, stop or disconnect. At most one adjustment per rack and four per manager.
- `rack-recover UUID` is for a reported apply or acknowledgement failure after reviewing the saved target. It starts a fresh model generation. After a manager restart always review and use explicit `rack-restart`. Old tickets become unknown. For automated fault examples see the [C2 report](reports/M3-C2.md).
