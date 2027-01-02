#!/bin/bash
# Run from repository root with a private session copy in target/s4/source.
set -euo pipefail
ulimit -c 0
umask 077
d=$PWD/target/s4
prefix=$HOME/.local/share/wineprefixes/arturia
if [[ ${1:-} != --private ]]; then
    test -f "$d/source"
    mkdir -p "$d/scratch"
    sandbox=$(mktemp -d "$d/run.XXXXXXXX")
    trap 'rm -rf -- "$sandbox"' EXIT
    cp -a --reflink=always "$prefix" "$sandbox/prefix"
    mkdir "$sandbox/data"
    timeout -k 3 500 bwrap --die-with-parent --unshare-net --unshare-pid \
        --ro-bind / / --dev /dev --proc /proc --tmpfs /tmp --tmpfs /run \
        --clearenv --setenv OUTER_NET "$(stat -Lc %i /proc/self/ns/net)" --setenv OUTER_MNT "$(stat -Lc %i /proc/self/ns/mnt)" \
        --dir /run/user/$UID --bind "$sandbox/prefix" "$prefix" \
        --bind "$sandbox/data" "$d/scratch" --setenv HOME "$HOME" \
        --setenv PATH /usr/bin:/bin --setenv USER "$USER" --setenv XDG_RUNTIME_DIR /run/user/$UID \
        --setenv PULSE_SERVER unix:/dev/null --setenv LANG C.UTF-8 \
        bash "$0" --private "$@"
    exit
fi
shift
test "$$" -le 2
test "$(stat -Lc %i /proc/self/ns/net)" != "$OUTER_NET"
test "$(stat -Lc %i /proc/self/ns/mnt)" != "$OUTER_MNT"
chmod 700 "$XDG_RUNTIME_DIR"
mkdir /tmp/.X11-unix
export __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json LIBGL_ALWAYS_SOFTWARE=1 __GLX_VENDOR_LIBRARY_NAME=mesa
printf 'swaybg_command -\nxwayland disable\noutput * mode 2560x1440\ndefault_border none\n' >/tmp/sway.conf
WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman sway --unsupported-gpu -c /tmp/sway.conf >/tmp/swaylog 2>&1 &
for i in {1..120}; do
    for s in "$XDG_RUNTIME_DIR"/wayland-*; do
        if test -S "$s"; then export WAYLAND_DISPLAY="$s"; break 2; fi
    done
    sleep .02
done
test -n "${WAYLAND_DISPLAY:-}"
mkfifo /tmp/ready
Xwayland :99 -glamor off -displayfd 3 -nolisten tcp -noreset 3>/tmp/ready &
read -r screen </tmp/ready
test "$screen" = 99
export DISPLAY=:99
exec python3 -Bu tests/owner/stage4.py "$@"
