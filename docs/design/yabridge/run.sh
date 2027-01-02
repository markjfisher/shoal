#!/usr/bin/env bash
# Linux x86-64 only. Pass a VST3-enabled yabridge build directory.
set -eu
ulimit -c 0
if (( $# < 1 || $# > 2 )); then
    echo "usage: run.sh BUILD_DIR [all|basic|end|stall|overlap]" >&2
    exit 2
fi
build=$(realpath "$1") || exit 2
mode=${2:-all}
case "$mode" in
    all)
        for test_mode in basic end stall overlap; do
            bash "$0" "$build" "$test_mode" || exit $?
        done
        echo "All required checks passed. Review overlap and timing diagnostics."
        exit 0 ;;
    basic|end|stall|overlap) ;;
    *) echo "Unknown mode: $mode" >&2; exit 2 ;;
esac
cd "$(dirname "$0")"
echo "Running $mode"
if [[ ! -x ./echo || ! -s Affinity.vst3 ]]; then
    echo "Build echo and Affinity.vst3 first" >&2
    exit 2
fi
for f in libyabridge-chainloader-vst3.so libyabridge-vst3.so yabridge-host.exe yabridge-host.exe.so; do
    test -s "$build/$f" || { echo "Missing $build/$f" >&2; exit 2; }
done
# Use a fresh home, Wine server and /tmp even if a desktop Wine server exists.
rc=0
timeout -k 3 45 bwrap --unshare-pid --unshare-net --die-with-parent \
    --ro-bind / / --proc /proc --dev /dev --tmpfs /tmp --tmpfs /run \
    --ro-bind "$build" /tmp/bridge --ro-bind "$PWD" /tmp/test --chdir /tmp/test \
    --clearenv --setenv HOME /tmp/home --setenv PATH /usr/bin:/bin \
    --setenv XDG_RUNTIME_DIR /tmp/runtime \
    --setenv WINEPREFIX /tmp/home/.wine --setenv WINEDEBUG -all \
    bash -eu -c '
        mkdir -m 700 "$XDG_RUNTIME_DIR"
        mkdir -p "$HOME/.local/share"
        ln -s /tmp/bridge "$HOME/.local/share/yabridge"
        wineboot -u || exit 2
        b=/tmp/Affinity.vst3/Contents
        mkdir -p "$b"/{x86_64-linux,x86_64-win}
        cp /tmp/bridge/libyabridge-chainloader-vst3.so "$b/x86_64-linux/Affinity.so"
        cp Affinity.vst3 "$WINEPREFIX/drive_c/"
        ln -s "$WINEPREFIX/drive_c/Affinity.vst3" "$b/x86_64-win/Affinity.vst3"
        exec ./echo "$b/x86_64-linux/Affinity.so" "$1"
    ' test "$mode" || rc=$?
case "$rc" in
    0) ;;
    10) echo "$mode: ordinary setter failed" >&2 ;;
    11) echo "$mode: recursive callback failed" >&2 ;;
    124) echo "$mode: timed out after 45 s. Check the last stage reached." >&2 ;;
    137) echo "$mode: killed (possible timeout escalation)" >&2 ;;
    *) echo "$mode: setup, assertion or process failure ($rc)" >&2 ;;
esac
exit "$rc"
