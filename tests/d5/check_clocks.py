"""Verify the archived pre-classification traces without launching any services."""

import json
from pathlib import Path

folder = Path("docs/reports/D5-investigation")
for dsp in ["gain", "mixed"]:
    for route in ["direct", "fanout"]:
        case = f"{dsp}-{route}"
        data = json.loads((folder / f"{case}.json").read_bytes())
        rows = data["callbacks"]
        rack = rows["rack"]
        assert all(
            r["finished"] and (r["num"], r["denom"], r["duration"]) == (1, 48000, 1024)
            for stream in rows.values()
            for r in stream
        )
        assert data["nodes"][str(rack[0]["driver"])][0] == "Private-Driver"
        for a, b in zip(rack, rows["generator"], strict=True):
            assert all(a[k] == b[k] for k in ["position", "clock_ns", "driver"])
        if route == "direct":
            assert all(
                r["driver"] == rack[0]["driver"] and not r["status"]
                for stream in rows.values()
                for r in stream
            )
            assert all(
                r["position"] == rack[0]["position"] + i * 1024
                for i, r in enumerate(rack)
            )
            print(case, len(rack), "rack callbacks, continuous")
        else:
            first, second = rack
            assert first["status"] == 0 and second["status"] == 24
            assert (
                second["position"] == 1024
                and second["inputs"] == second["outputs"] == 1
            )
            assert data["nodes"][str(second["driver"])][:2] == ["mic_sink", True]
            assert rows["generator"][1]["status"] == 1
            begin, end, src, dst = data["links"][2]
            assert dst == "mic_sink:input_FL" and begin <= second["ns"] <= end
            assert data["worker"]["state"] == "quarantined"
            print(
                case,
                first["driver"],
                "to",
                second["driver"],
                "elapsed ns",
                second["ns"] - first["ns"],
                "within link command ns",
                second["ns"] - begin,
                end - second["ns"],
            )
