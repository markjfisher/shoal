"""Wet return and output strip order for asymmetric racks."""

import json, subprocess as sp, copy, math, uuid
from studio import it
from signal_check import job, amp, host, err


def check(n):
    q = job([(amp, "amp_mono", {"p0": 2})])
    p = q["processors"][0]
    p.update(inputs=[], outputs=[])
    r = q["plan"]
    for _ in range(n - 1):
        extra = copy.deepcopy(r["inputs"][0])
        extra["port"].update(id=str(uuid.uuid4()), label="Duplicate")
        r["inputs"].append(extra)
    ports = [b["port"] for b in r["inputs"]]
    right = copy.deepcopy(r["outputs"][0])
    right["port"].update(id=str(uuid.uuid4()), label="Right")
    right["sends"] = [dict(source=ports[-1]["id"], coefficient=-0.5)]
    r["outputs"].append(right)

    def edge(a, b, w=1):
        return {"from": a, "to": b, "weight": w}

    root = r["id"]
    k = p["id"]
    cables = [edge([root, 0], [k, 0]), edge([k, 0], [root, 0])]
    if n > 1:
        cables.append(edge([root, 1], [root, 2]))
    q["network"] = dict(
        id=root,
        inputs=ports,
        outputs=ports,
        nodes=[dict(id=k, name="Gain", kind="plugin")],
        cables=cables,
    )
    samples = [
        [
            1.0 if i == 0 else 0 if i < 128 else 0.15 * math.sin(i * 0.05 * (j + 1))
            for i in range(4800)
        ]
        for j in range(n)
    ]
    q["samples"] = samples
    with sp.Popen([host, "render"], stdin=sp.PIPE, stdout=sp.PIPE) as proc:
        result = json.loads(proc.communicate((json.dumps(q) + "\n").encode())[0])
    assert "error" not in result, result.get("error")
    if n > 1:
        assert not any(result["wet"][1])
    errors = []
    for i, source in enumerate([samples[0], samples[1 if n > 1 else 0]]):
        gain = 2 if not i else -0.5 if n > 1 else -1
        errors.append(
            err(
                result["output"][i],
                [x * gain * min(1, (j + 1) / 240) for j, x in enumerate(source)],
            )
        )
    print("PASS", n, "x 2 max errors", errors)


for count in [1, 3]:
    check(count)
