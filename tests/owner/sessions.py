"""Focused session handover checks on the private M0 graph."""

from contextlib import ExitStack
import json
import socket
import time
import uuid
from repatch import Repatch
from c4 import sink, route, studio as example


def request(f, op, target, doc=None):
    with socket.socket(socket.AF_UNIX) as client:
        client.settimeout(15)
        client.connect(str(next((f.root / "shoal").glob("*.sock"))))
        msg = dict(
            version=1,
            session=f.base[-1],
            remote=str(f.socket),
            op=op,
            argument=json.dumps(
                [target, doc["uuid"], doc["revision"]] if doc else target
            ),
            expect=f.call("rack-preview")["expect"],
            edit=True,
            release=False,
        )
        client.sendall(json.dumps(msg).encode() + b"\n")
        return json.loads(client.makefile().readline())


def main():
    with ExitStack() as stack:

        def setup(doc, _):
            doc["nodes"].extend(example["nodes"][:2])
            doc["routes"].append(
                route(str(uuid.uuid4()), sink("games", out=True), sink("record"))
            )

        f = Repatch(stack, setup, runtime_info=True)
        path = f.root / "data/shoal/sessions"
        path.mkdir(parents=True, exist_ok=True)
        config = f.root / "shoal/config.toml"
        info = f.root / "runtime.json"
        studio = json.loads(f.session.read_text())
        other = dict(studio, uuid=str(uuid.uuid4()))
        (path / "other.json").write_text(json.dumps(other))
        config.write_text('[session]\ndefault = "other"\n# keep me\n')
        f.link("capture:capture_AUX0", "mic_sink:input_FL")

        def ready(s):
            return (
                s["routes"][0]["state"] == "satisfied"
                and s["muted_workers"][0]["state"] == "bound"
            )

        live = f.wait(ready)
        time.sleep(0.25)
        response = request(
            f,
            "virtual-device",
            dict(
                action="create",
                name="shared",
                label="Shared",
                **{"class": "Audio/Sink"}
            ),
        )
        assert response["code"] == 0, response
        f.wait(lambda s: not s["virtual_devices"]["busy"])

        def shared():
            return next(
                row["info"]["props"]["object.serial"]
                for row in f.dump()
                if row.get("info", {}).get("props", {}).get("node.name") == "shared"
            )

        device = shared()
        time.sleep(0.25)
        before = f.links()
        assert len(before) == 2, before
        assert request(f, "session-switch", "other", studio)["code"] == 2
        # Refuse publication after preparation. The original worker and both wires must survive.
        response = request(f, "session-switch", "other", other)
        assert response["code"] == 2 and "cancelled" in response["message"], response
        assert f.wait(ready)["muted_workers"][0]["pid"] == f.pid
        assert f.links() == before and f.session.with_suffix(".running").exists()
        assert not (path / "other.running").exists()
        info.write_text(
            json.dumps(
                dict(instance=live["instance"], pid=f.p.pid, file=str(f.session))
            )
        )
        for op, name, doc in [
            ("session-switch", "other", other),
            ("session-rename", "renamed", other),
            ("session-switch", "studio", studio),
        ]:
            time.sleep(0.25)
            response = request(f, op, name, doc)
            assert response["code"] == 0, response
            f.base[-1] = name
            state = f.wait(ready, timeout=5)
            assert (
                state["uuid"] == doc["uuid"] and state["instance"] == live["instance"]
            )
            assert json.loads(info.read_text())["file"].endswith("/" + name + ".json")
            assert device == shared() and len(before.items() & f.links().items()) == 1
        assert (
            "renamed.json" in config.read_text() and "# keep me" in config.read_text()
        )
        assert json.loads((path / "renamed.json").read_text()) == other
        time.sleep(0.3)
        f.stop()


if __name__ == "__main__":
    main()
