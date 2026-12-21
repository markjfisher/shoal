#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
out=target/d5/steady
mkdir -p "$out"
cc -O2 -Wall -Werror -DSHOAL_D5_TIMINGS -DSHOAL_D5_TRACE tests/d5/probe.c $(pkg-config --cflags --libs libpipewire-0.3) -o "$out/probe"
cc -O2 -Wall -Werror tests/d5/steady/verify.c -lm -o "$out/verify"
SHOAL_D5_TIMINGS=1 cargo build --release --locked --features private-d5,service-qa,gui-qa
cp target/release/{shoal,shoal-ladspa} "$out/"
cp target/d5/voice.json "$out/"
cc -O2 -Wall -Werror -DSHOAL_QA src/service/worker/muted.c $(pkg-config --cflags --libs libpipewire-0.3) -o "$out/shoal-muted"
cargo build --release --locked --features lv2
tests/m3/build.sh
rustc --cfg d5_sum --edition 2024 --crate-type staticlib -D warnings -C panic=abort -O \
  -L dependency=target/release/deps --extern shoal=target/release/libshoal.rlib \
  tests/m3/bridge.rs -o "$out/sum.a"
cc -O2 -Wall -Werror tests/m3/host.c "$out/sum.a" \
  $(pkg-config --cflags --libs libpipewire-0.3) -lm -ldl -pthread -o "$out/sum"
