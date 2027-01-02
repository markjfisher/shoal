#!/usr/bin/env bash
# Linux x86-64 only. Pass an absolute VST3-enabled yabridge build directory.
set -eu
ulimit -c 0
build=$(realpath "${1:?usage: run.sh BUILD_DIR [basic|end|stall|overlap]}")
mode=${2:-basic}
case "$mode" in basic|end|stall|overlap) ;; *) exit 2 ;; esac
cd "$(dirname "$0")"
for f in libyabridge-chainloader-vst3.so libyabridge-vst3.so yabridge-host.exe yabridge-host.exe.so; do
    test -f "$build/$f" || { echo "Missing $build/$f" >&2; exit 2; }
done
# Use a fresh home, Wine server and /tmp even if a desktop Wine server exists.
exec timeout -k 3 45 bwrap --unshare-pid --unshare-net --die-with-parent \
    --ro-bind / / --proc /proc --dev /dev --tmpfs /tmp --tmpfs /run \
    --ro-bind "$build" /tmp/bridge --ro-bind "$PWD" /tmp/test --chdir /tmp/test \
    --clearenv --setenv HOME /tmp/home --setenv PATH /usr/bin:/bin \
    --setenv WINEPREFIX /tmp/home/.wine --setenv WINEDEBUG -all \
    bash -eu -c '
        mkdir -p "$HOME/.local/share"
        ln -s /tmp/bridge "$HOME/.local/share/yabridge"
        wineboot -u
        b=/tmp/Affinity.vst3/Contents
        mkdir -p "$b"/{x86_64-linux,x86_64-win}
        cp /tmp/bridge/libyabridge-chainloader-vst3.so "$b/x86_64-linux/Affinity.so"
        cp Affinity.vst3 "$WINEPREFIX/drive_c/"
        ln -s "$WINEPREFIX/drive_c/Affinity.vst3" "$b/x86_64-win/Affinity.vst3"
        exec ./echo "$b/x86_64-linux/Affinity.so" "$1"
    ' test "$mode"
