#!/bin/bash
# All paths are local to this checkout. No install, service or package actions.
set -euo pipefail
cd "$(dirname "$0")/../../.."
work=$PWD/target/pw-lab
mkdir -p "$work"
if [[ ! -f $work/pw.tar.gz ]]; then
    curl -fLsS https://codeload.github.com/PipeWire/pipewire/tar.gz/refs/tags/1.6.12 -o "$work/pw.tar.gz"
fi
echo "73dd5d5c7e67993d33de0930df5189bd5cb8883d8e3c81ab7866b1370f029eb3  $work/pw.tar.gz" | sha256sum -c -
src=$work/pipewire-1.6.12
if [[ ! -d $src ]]; then
    tar -xzf "$work/pw.tar.gz" -C "$work"
    python3 tests/m3/internal/instrument.py "$src"
fi
if [[ ! -f $work/build/build.ninja ]]; then
    meson setup "$work/build" "$src" --wrap-mode=nodownload --prefix="$work/private" \
        --libdir=lib --buildtype=release -Dauto_features=disabled -Dsession-managers=[] \
        -Dspa-plugins=enabled -Daudioconvert=enabled -Dsupport=enabled
fi
ninja -j6 -C "$work/build" src/pipewire/libpipewire-0.3.so.0.1612.0 \
    src/modules/libpipewire-module-{access,adapter,client-node,link-factory,metadata,protocol-native,spa-node-factory}.so \
    spa/plugins/{audioconvert/libspa-audioconvert,audiomixer/libspa-audiomixer,support/libspa-support}.so
tests/m3/build-age.sh --c-only
