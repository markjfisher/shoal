#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
out=target/m3b
mkdir -p "$out"
cargo build --locked --release --lib
rustc --edition 2024 --crate-type staticlib -D warnings -C panic=abort -O \
  -L dependency=target/release/deps --extern shoal=target/release/libshoal.rlib \
  tests/m3/bridge.rs -o "$out/bridge.a"
cc -O2 -Wall -Werror tests/m3/host.c "$out/bridge.a" \
  $(pkg-config --cflags --libs libpipewire-0.3) -lm -ldl -pthread -o "$out/host"
