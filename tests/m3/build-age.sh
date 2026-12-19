#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
out=target/m3b
mkdir -p "$out"
build() {
    local name=$1
    shift
    cc -O2 -Wall -Werror -DAGE_PROBE tests/m3/host.c "$@" \
        $(pkg-config --cflags --libs libpipewire-0.3) -lm -pthread -o "$out/age-$name"
}
if [[ ${1:-} != --c-only ]]; then
    tests/m3/build.sh
    build rust "$out/bridge.a" -ldl
fi
build c -DC_ONLY
build dsp -DC_ONLY -DDSP_HELPER -Wno-unused-function
