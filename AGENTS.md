## Mandatory Xvfb test isolation

Headless X servers have removed the host Hyprland/XWayland socket at
`/tmp/.X11-unix/X0`, breaking unrelated desktop applications.

- Run X11 GUI tests in a private mount namespace with a fresh `/tmp` and a
  private network namespace to isolate both filesystem and abstract sockets.
  Inside it, use `xvfb-run --server-num=99 --auto-servernum ./test-program`.
  Keep this order. The Arch wrapper scans lock files when it reads
  `--auto-servernum`. A later `--server-num=99` resets the result.
- Never use display `:0` for Xvfb. Avoid `--auto-display` and bare
  `Xvfb -displayfd`, which can start probing at zero. If the wrapper or
  isolation is unavailable, stop the test and report the missing prerequisite.
- For XWayland-specific tests, isolate the server and clients together as in
  `tests/m5/editor.py`. Disable XWayland for Wayland-only headless compositors.
- Never delete or modify another process's X11 sockets, symlinks or locks.
  Only terminate servers created by the current test.
- Scope `DISPLAY` and `XAUTHORITY` to test subprocesses. Never change the
  systemd user session's graphical environment.
