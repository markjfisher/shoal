"""Exercise the installed launcher's first status frame without opening IPC."""

import contextlib
import io
import runpy
import sys

status = runpy.run_path(sys.argv[1])["status"]
worker = dict(
    name="Master",
    state="starting",
    render_permitted=False,
    fault=None,
    restart_required=False,
    applied_sequence=None,
)
snapshot = dict(
    instance="test",
    service="active",
    phase="Live",
    uuid="test",
    revision=1,
    fault=None,
    muted_workers=[worker],
    routes=[],
)
status.__globals__["call"] = lambda *_: snapshot
for report in (
    None,
    {"progress": None},
    {"progress": {"last": None}, "meters": None},
    {
        "progress": {"last": {"duration": 1024}},
        "meters": {"outputs": [{"over_range": True}]},
    },
):
    worker["native"] = report
    with contextlib.redirect_stdout(io.StringIO()) as captured:
        status({"file": "studio.json"}, False)
    text = captured.getvalue()
    if report and report.get("meters"):
        assert "1024 frames" in text and "peak hold > 0 dBFS on output 1" in text
    else:
        assert "no clock observation" in text
print("PASS nullable startup telemetry and observed overload status")
