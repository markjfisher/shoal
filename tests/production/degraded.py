"""Verify path-local inhibition, recovery and persistence on a private replica."""

import os, sys, json
from contextlib import ExitStack

assert __debug__ and os.environ["SHOAL_INSTALLED_TEST"]
sys.path.insert(0, "tests/owner")
from check import Preview


def others(s):
    return all(w["render_permitted"] and not w["fault"] for w in s["muted_workers"][1:])


for cause in ("missing", "changed", "held", "absent"):
    with ExitStack() as stack:
        f = Preview(stack)
        if cause == "missing":
            f.env["LADSPA_PATH"] = "/usr/lib/ladspa"
        if cause == "changed":
            f.doc["chains"][0]["processors"][0]["plugin"]["sha256"] = "1" * 64
            f.session.write_text(json.dumps(f.doc))
        if cause == "absent":
            f.cmd("V")
        f.launch(missing=cause in ("missing", "changed"))
        f.edit("activate")
        if cause == "held":
            s = f.wait(lambda t: len(t["links"]) == 41 and others(t))
            f.edit("rack-stop", s["muted_workers"][0]["id"], "--release")
            f.wait(lambda t: len(t["links"]) == 36)
            f.shutdown()
            f.launch()
            f.edit("activate")
        if cause == "absent":
            f.wait(
                lambda t: all(w["render_permitted"] for w in t["muted_workers"][2:])
                and all(not w["render_permitted"] for w in t["muted_workers"][:2])
            )
            f.cmd("W")
            f.wait(
                lambda t: len(t["links"]) == 41
                and others(t)
                and t["muted_workers"][0]["render_permitted"]
            )
        else:
            s = f.wait(
                lambda t: others(t) and t["muted_workers"][0]["restart_required"]
            )
            assert not s["muted_workers"][0]["render_permitted"]
        f.shutdown()
        print("PASS", cause)
