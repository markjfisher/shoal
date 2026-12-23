"""Private service IPC. Never connect to the desktop or load its device library."""

from contextlib import ExitStack
import json, os, socket, sys, time
from pathlib import Path

assert __debug__ and os.environ["SHOAL_INSTALLED_TEST"]
sys.path.insert(0, "tests/owner")
from check import Preview

with ExitStack() as stack:
    f = Preview(stack)
    assert Path(f.env["XDG_CONFIG_HOME"]) == f.root
    f.env["LV2_PATH"] = Path.home() / "audio/plugins/lv2"
    f.launch()
    f.stage()
    session = f.session.read_bytes()
    config = f.root / "shoal/virtual-devices.json"
    drop = f.root / "pipewire/pipewire.conf.d/43-studio buses.conf"
    drop.parent.mkdir(parents=True)
    if len(sys.argv) > 1:
        drop.write_bytes(Path(sys.argv[1]).read_bytes())
    else:
        devices = []
        for i in range(11):
            kind = "Audio/Sink" if i < 8 else "Audio/Source/Virtual"
            opts = (
                ""
                if i >= 8
                else f'monitor.channel-volumes = {"true" if i else "false"} monitor.passthrough = true'
            )
            devices.append(
                f'{{ factory = adapter args = {{ factory.name = support.null-audio-sink node.name = example{i} node.description = "Audio {i}" media.class = {kind} audio.position = [ FL FR ] {opts} }} }}'
            )
        drop.write_text(
            "context.objects = [\n" + "\n".join(devices) + "\n]\ncontext.modules = []\n"
        )

    def settled(n):
        s = f.wait(
            lambda t: not t["virtual_devices"]["busy"]
            and not t["pending"]
            and len(t["virtual_devices"]["owned"]) == n,
            timeout=7,
        )
        assert not s["virtual_devices"]["error"], s["virtual_devices"]
        return s["virtual_devices"]

    def send(action, fail=False, **extra):
        s = f.call("status", allow=(0, 1))
        with socket.socket(socket.AF_UNIX) as sock:
            sock.settimeout(5)
            sock.connect(str(next((f.root / "shoal").glob("*.sock"))))
            sock.sendall(
                json.dumps(
                    dict(
                        version=1,
                        session="studio",
                        remote=str(f.socket),
                        op="virtual-device",
                        edit=action != "inspect",
                        release=False,
                        expect=s["expect"],
                        argument=json.dumps(dict(action=action, **extra)),
                    )
                ).encode()
                + b"\n"
            )
            reply = json.loads(sock.makefile("rb").readline())
            assert reply["code"] == (2 if fail else 0), reply
            return reply.get("value")

    fields = {"name": "try_sink", "label": "Try", "class": "Audio/Sink"}
    send("create", **fields)
    created = settled(1)
    uid = created["devices"][0]["uuid"]
    send("create", fail=True, **fields)
    send("rename", uuid=uid, label="Still here")
    assert settled(1)["owned"] == created["owned"]
    send("remove", uuid=uid)
    assert not settled(0)["devices"]
    source = str(drop)
    send("inspect", source="relative.conf", fail=True)
    send("inspect", source=str(f.root / "missing.conf"), fail=True)
    preview = send("inspect", source=source)
    assert preview["source"] == source and preview["drop_in"]
    assert not settled(0)["devices"]
    copy = f.root / "43-studio buses.conf"
    copy.write_bytes(drop.read_bytes())
    send("stage", source=str(copy), digest=preview["digest"], fail=True)
    copy.write_text(
        'context.objects = [ { factory = adapter args = { factory.name = support.null-audio-sink node.name = extra_bus node.description = "Separate bus" media.class = Audio/Sink audio.position = [ FL FR ] } } ]'
    )
    other = send("inspect", source=str(copy))
    assert not other["drop_in"]
    copy.write_text(copy.read_text() + " ")
    send("stage", source=str(copy), digest=other["digest"], fail=True)
    other = send("inspect", source=str(copy))
    snapshot = copy.read_bytes()
    assert len(preview["devices"]) == 11
    assert not preview["devices"][0]["channel_volumes"]
    send("stage", source=source, digest="changed", fail=True)
    send("stage", source=source, digest=preview["digest"])
    assert not any(d["enabled"] for d in settled(0)["devices"])
    null = settled(0)["devices"][0]
    send("monitor_channels", uuid=null["uuid"], linked=True)
    assert settled(0)["devices"][0]["channel_volumes"]
    send("monitor_channels", uuid=null["uuid"], linked=False)
    send("activate", source=source, fail=True)
    assert len(send("inspect", source=source)["devices"]) == 11
    send("stage", source=source, digest=preview["digest"], fail=True)
    send("stage", source=str(copy), digest=other["digest"])
    send("activate", source=str(copy))
    group = settled(1)
    assert [d["name"] for d in group["devices"] if d["enabled"]] == ["extra_bus"]
    send("activate", source=source, fail=True)
    send("deactivate", source=str(copy))
    assert all(not d["enabled"] for d in settled(0)["devices"])
    assert copy.read_bytes() == snapshot
    assert {d["source"] for d in json.loads(config.read_bytes())["devices"]} == {
        source,
        str(copy),
    }
    print("Independent import and activation passed")
    drop.rename(drop.with_suffix(".disabled"))
    print("Private import staged", len(preview["devices"]), flush=True)
    if len(sys.argv) > 1:
        send("activate", source=source, fail=True)
        print("Colliding external names blocked")
    else:
        send("activate", source=source)
        settled(11)
        before = config.read_bytes()
        f.server.stdin.write(b"~")
        f.server.stdin.flush()
        time.sleep(0.75)
        f.cmd("!s")
        f.wait(
            lambda t: t["generation"] > 1
            and all(w["render_permitted"] for w in t["muted_workers"]),
            timeout=15,
        )
        assert len(settled(11)["devices"]) == 12
        assert not next(d for d in settled(11)["devices"] if d["name"] == "extra_bus")[
            "enabled"
        ]
        assert before == config.read_bytes()
        send("activate", source=str(copy))
        settled(12)
        send("deactivate", source=source)
        assert [d["name"] for d in settled(1)["devices"] if d["enabled"]] == [
            "extra_bus"
        ]
        send("deactivate", source=str(copy))
        assert all(not d["enabled"] for d in settled(0)["devices"])
        print("Private service restored all eleven once and deactivated them")
    assert f.session.read_bytes() == session
    f.stop()
