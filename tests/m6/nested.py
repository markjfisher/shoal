"""Independent graph producer for the unchanged M5 direct-ABI comparison."""

import copy, uuid


def nested(q):
    j = copy.deepcopy(q)

    def key():
        return str(uuid.uuid4())

    r = j["plan"]
    ports = [x["port"] for x in r["inputs"]]

    def scope(k, ins, outs):
        return dict(id=k, inputs=ins, outputs=outs, nodes=[], cables=[])

    def edge(g, a, b):
        g["cables"].append({"from": a, "to": b, "weight": 1})

    root = scope(r["id"], ports, ports)
    j["network"] = root
    lane = j["processors"][0]["inputs"][0]
    side = next(i for i, x in enumerate(ports) if x["id"] == lane)
    for i in range(len(ports)):
        if i != side:
            edge(root, [r["id"], i], [r["id"], i])
    g = root
    for level in range(4):
        child = scope(
            key(), [dict(id=key(), label="In")], [dict(id=key(), label="Out")]
        )
        g["nodes"].append(dict(id=child["id"], name="Group", kind=dict(rack=child)))
        i = side if level == 0 else 0
        edge(g, [g["id"], i], [child["id"], 0])
        edge(g, [child["id"], 0], [g["id"], i])
        g = child
    k = g["id"]
    for t in j["processors"]:
        t.update(inputs=[], outputs=[])
        g["nodes"].append(dict(id=t["id"], name="Processor", kind="plugin"))
        edge(g, [k, 0], [t["id"], 0])
        k = t["id"]
    edge(g, [k, 0], [g["id"], 0])
    return j
