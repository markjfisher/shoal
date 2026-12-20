"""A retained RNNoise lane must match an uninterrupted reference at every edit."""

from studio import it, bundle
from signal_check import job, amp
from nested import nested
import json, subprocess as sp, random, copy, uuid
from contextlib import ExitStack
from pathlib import Path


def check():
    original = json.loads(Path("target/m5/mixed.json").read_text())["chains"][0][
        "processors"
    ][1]
    q = job([], 2)
    p = copy.deepcopy(original)
    p.update(
        inputs=[q["plan"]["inputs"][0]["port"]["id"]],
        outputs=[q["plan"]["inputs"][0]["port"]["id"]],
    )
    q.update(processors=[p], paths=[str(bundle)])
    grouped = nested(q)
    dry = copy.deepcopy(grouped)
    root = dry["network"]
    k = root["id"]
    p = grouped["processors"][0]

    def wire(a, b):
        return {"from": a, "to": b, "weight": 1}

    root.update(
        nodes=[dict(id=p["id"], kind="plugin", name="RNNoise")],
        cables=[
            wire([k, 1], [k, 1]),
            wire([k, 0], [p["id"], 0]),
            wire([p["id"], 0], [k, 0]),
        ],
    )
    dual = copy.deepcopy(grouped)
    x = copy.deepcopy(p)
    x["id"] = str(uuid.uuid4())
    dual["processors"].insert(0, x)
    dual["paths"].insert(0, str(bundle))
    g = dual["network"]
    g["nodes"].append(dict(id=x["id"], name="Other", kind="plugin"))
    g["cables"] = g["cables"][1:] + [
        wire([k, 1], [x["id"], 0]),
        wire([x["id"], 0], [k, 1]),
    ]
    rng = random.Random(848)

    def window(proc, plan, pcm):
        proc.stdin.write((json.dumps(dict(plan, samples=pcm)) + "\n").encode())
        proc.stdin.flush()
        frame = json.loads(proc.stdout.readline())
        assert "error" not in frame, frame.get("error")
        return frame

    with ExitStack() as stack:

        def start():
            return stack.enter_context(
                sp.Popen(
                    ["target/debug/shoal-ladspa", "render"],
                    stdin=sp.PIPE,
                    stdout=sp.PIPE,
                )
            )

        ref = start()
        actual = start()
        other = None
        count = 0
        for i in range(32):
            plan = dry if i < 3 or i >= 28 else grouped
            if 8 <= i < 24:
                plan = dual
                if i in [8, 16]:
                    if other:
                        other.stdin.close()
                    other = start()
                    plan = dict(dual, restart=[x["id"]])
                    if i == 16:
                        x.update(copy.deepcopy(x["presets"]["Speech"]))
                if i == 12:
                    x["controls"]["enabled"] = 0
            audio = [[rng.uniform(-0.2, 0.2) for _ in range(4800)] for _ in range(2)]
            first = window(ref, q, audio)
            second = window(actual, plan, audio)
            assert any(first["wet"][0])
            for layer in ["wet", "output"]:
                assert first[layer][0] == second[layer][0], (i, layer)
            if plan.get("paths") == dual["paths"]:
                alt = window(other, plan, audio)
                assert alt["wet"][1] == second["wet"][1]
            count += len(second["sizes"])
        for p in [ref, actual, other]:
            p.stdin.close()
    print(
        "PASS 153600 retained RNNoise samples",
        count,
        "blocks, nested, inserted first, bypassed, preset, removed, flattened",
    )


if __name__ == "__main__":
    check()
