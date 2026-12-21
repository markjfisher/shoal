#!/bin/bash
# Use the same cached upstream archive as the B investigation. No installation.
set -euo pipefail
cd "$(dirname "$0")/../../.."
work=$PWD/target/d5/sink
echo "73dd5d5c7e67993d33de0930df5189bd5cb8883d8e3c81ab7866b1370f029eb3  target/pw-lab/pw.tar.gz" | sha256sum -c -
mkdir -p "$work/src"
tar xf target/pw-lab/pw.tar.gz --strip-components=1 -C "$work/src"
python tests/d5/sinks/instrument.py
if [[ ! -e $work/build/build.ninja ]]; then
    meson setup "$work/build" "$work/src" --wrap-mode=nodownload --prefix="$work/private" \
        --libdir=lib --buildtype=release -Dauto_features=disabled -Dsession-managers=[] \
        -Dspa-plugins=enabled -Daudioconvert=enabled -Dsupport=enabled
fi
ninja -j6 -C "$work/build" src/pipewire/libpipewire-0.3.so.0.1612.0 \
    src/modules/libpipewire-module-{access,adapter,client-node,link-factory,metadata,protocol-native,spa-node-factory}.so \
    spa/plugins/{audioconvert/libspa-audioconvert,audiomixer/libspa-audiomixer,support/libspa-support}.so
cc -Wall -Werror -DSHOAL_D5_TRACE tests/d5/probe.c $(pkg-config --cflags --libs libpipewire-0.3) -o "$work/probe"
