"""Delete an exact stereo selection in the attached GUI on the private fixture."""

import os, sys

assert __debug__ and os.environ["SHOAL_INSTALLED_TEST"]
sys.path.insert(0, "tests/owner")
from desktop import ExitStack, Preview, workflow

with ExitStack() as stack:
    f = Preview(stack)
    f.env["XDG_CONFIG_HOME"] = f.root
    workflow(f, stack, "delete")
