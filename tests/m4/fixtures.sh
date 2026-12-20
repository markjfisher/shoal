#!/bin/bash
# Extract only under target. No pacman transaction and no sound device.
set -euo pipefail
mkdir -p target/m4
cd target/m4
pacman -Sp --print-format '%n %l %h' espeak-ng zam-plugins-ladspa |while read name url hash;do
test -f "$name.pkg" || curl -fsSL --max-time 20 "$url" -o "$name.pkg"
echo "$hash  $name.pkg"|sha256sum -c;bsdtar -xf "$name.pkg"
done
LD_LIBRARY_PATH="$PWD/usr/lib" ESPEAK_DATA_PATH="$PWD/usr/share/espeak-ng-data" usr/bin/espeak-ng --path="$PWD/usr/share" -v en-gb -w sample.wav 'The quiet boat sailed past the lighthouse. Check this microphone and turn down the noise.'
