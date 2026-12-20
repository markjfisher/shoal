"""One named private comparison, no retries. Run with trace binaries only."""

import json
import os
import struct
import sys
import time
from contextlib import ExitStack

import live
from live import Live, worker

fields = "ns clock_ns position duration inputs outputs driver num denom flags status finished".split()


def read(path):
    return [
        dict(zip(fields, row, strict=True))
        for row in struct.iter_unpack("=6Q6I", path.read_bytes())
        if row[0]
    ]


class Comparison(Live):
    def probe(self, key, source=False, seconds=12):
        # Feed the same recorded test input through both gain and mixed chains.
        original = self.voice
        self.voice = True
        try:
            p = super().probe(key, source, seconds)
            self.names[key] = p.pid
            return p
        finally:
            self.voice = original

    def link(self, *args):
        start = time.monotonic_ns()
        try:
            super().link(*args)
        finally:
            self.events.append([start, time.monotonic_ns(), *args])

    def setup(self):
        self.events = []
        self.names = {"rack": worker(self.status, self.id)["pid"]}
        assert (self.root / f"clock-{self.names['rack']}").exists()
        nodes = {
            o["id"]: o["info"]["props"]
            for o in self.dump()
            if o["type"].endswith(":Node")
        }
        self.nodes = {
            k: [v.get("node.name"), v.get("node.driver"), v.get("priority.driver")]
            for k, v in nodes.items()
        }
        assert not self.links()

    def save(self, target):
        rows = {k: read(self.root / f"clock-{pid}") for k, pid in self.names.items()}
        audit = [e for e in self.cmd("a") if e[-1] in ("Link", "Node", "Port")]
        meta = dict(
            nodes=self.nodes,
            links=self.events,
            audit=audit,
            load=os.getloadavg(),
            callbacks=rows,
        )
        if self.p.poll() is None:
            meta["worker"] = worker(self.wait(), self.id)
        target.write_text(json.dumps(meta, separators=(",", ":")) + "\n")
        for name, events in rows.items():
            print(
                name,
                len(events),
                [(r["driver"], r["position"], r["status"]) for r in events[:6]],
            )


if __name__ == "__main__":
    dsp, route = sys.argv[1:]
    assert dsp in ("gain", "mixed") and route in ("direct", "fanout")
    live.out = live.out / "trace"
    target = live.out / f"{dsp}-{route}.json"
    assert not target.exists()
    with ExitStack() as stack:
        f = Comparison(stack, 1024, dsp == "mixed")
        f.setup()
        try:
            f.live(fanout=route == "fanout")
        finally:
            f.save(target)
