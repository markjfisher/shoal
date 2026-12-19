#!/bin/bash
set -eu
cd "$(dirname "$0")/../../.."
here=$PWD/tests/m3/internal
cd target/pw-lab
echo "73dd5d5c7e67993d33de0930df5189bd5cb8883d8e3c81ab7866b1370f029eb3  pw.tar.gz" | sha256sum -c -
mkdir -p pristine
tar xzf pw.tar.gz --strip-components=1 -C pristine pipewire-1.6.12/src/pipewire/{filter,impl-port}.c
cd build
cc -I../pristine/src -Isrc -I. -I../pipewire-1.6.12/src -I../pipewire-1.6.12 -Ispa/include \
   -I../pipewire-1.6.12/spa/include -I../pipewire-1.6.12/spa/include-private \
   -D_GNU_SOURCE -DFASTPATH -DSPA_AUDIO_MAX_CHANNELS=128u -O2 -ffunction-sections -fdata-sections \
   "$here"/replay-{filter,port}.c -Wl,--gc-sections -lm -o replay
./replay early
status=0
for order in mid split; do
    ./replay "$order" || status=$?
done
exit "$status"
