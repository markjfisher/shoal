"""Read-only browser protocol for private coordinator tests."""

import json
import socket
from pathlib import Path


def request(f, op, generation=None, offset=0):
    msg = dict(
        version=1,
        session="studio",
        remote=str(f.socket),
        op=op,
        edit=False,
        release=False,
        expect=generation,
        argument=None if op == "canvas" else str(offset),
    )
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
        client.settimeout(5)
        client.connect(
            str(next((Path(f.env["XDG_RUNTIME_DIR"]) / "shoal").glob("*.sock")))
        )
        client.sendall(json.dumps(msg).encode() + b"\n")
        with client.makefile("rb") as stream:
            raw = stream.readline(4194305)
        assert raw.endswith(b"\n") and len(raw) <= 4194304
        return json.loads(raw), len(raw)


def index(f, meta):
    rows, total = [], 0
    while len(rows) < meta["count"]:
        reply, size = request(f, "catalog-index", meta["generation"], len(rows))
        assert reply["code"] == 0 and reply["generation"] == meta["generation"]
        assert reply["offset"] == len(rows) and reply["rows"] and size <= 262144
        total += size
        rows.extend(reply["rows"])
    assert len(rows) == meta["count"]
    return rows, total


def descriptor(f, label):
    meta = f.wait(lambda s: not s["studio"]["scanning"])["studio"]["catalog"]
    rows, _ = index(f, meta)
    n = next(n for n, row in enumerate(rows) if row["label"] == label)
    reply, _ = request(f, "catalog-descriptor", meta["generation"], n)
    assert reply["descriptor"]["sha256"] == rows[n]["sha256"]
    return reply["descriptor"]
