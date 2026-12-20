#!/bin/bash
set -euo pipefail
mkdir -p target/m5
cd target/m5
read -r url hash < <(pacman -Sp --print-format '%l %h' zam-plugins-lv2 | tail -1)
test -s zam.pkg || curl -fsSL --max-time 30 "$url" -o zam.pkg
echo "$hash  zam.pkg" | sha256sum -c
bsdtar -xf zam.pkg 'usr/lib/lv2/ZamComp.lv2'
