#!/bin/bash
set -eu
cd "$(dirname "$0")/../../.."
out=target/m3b
mkdir -p "$out"
cargo build --locked --release --lib
rustc --edition 2024 --crate-type staticlib -D warnings -C panic=abort -O \
  --cfg lifecycle -L dependency=target/release/deps --extern shoal=target/release/libshoal.rlib \
  tests/m3/bridge.rs -o "$out/lifecycle.a"
cc -O2 -Wall -Werror -DLIFECYCLE tests/m3/host.c "$out/lifecycle.a" \
  $(pkg-config --cflags --libs libpipewire-0.3) -lm -ldl -pthread -o "$out/lifecycle"
