#!/bin/bash
# Local copy of the verified 1.6.12 archive only. No installation or downloads.
set -euo pipefail
cd "$(dirname "$0")/../../.."
if [[ -x target/pw-lab/env/bin/meson ]]; then export PATH="$PWD/target/pw-lab/env/bin:$PATH"; fi
work=$PWD/target/d5/edges
src=$work/pipewire-1.6.12
archive=target/pw-lab/pw.tar.gz
echo "73dd5d5c7e67993d33de0930df5189bd5cb8883d8e3c81ab7866b1370f029eb3  $archive" | sha256sum -c -
mkdir -p "$work"
if [[ -d $src ]]; then (cd "$work" && sha256sum -c probes.sha256); fi
if [[ ! -d $src ]]; then
    tar -xzf "$archive" -C "$work"
    python3 tests/d5/steady/edge_probes.py "$src"
    sha256sum "$PWD/tests/d5/steady/edge_probes.py" "$PWD/tests/m3/internal/events.h" > "$work/probes.sha256"
fi
if [[ ! -f $work/build/build.ninja ]]; then
    meson setup "$work/build" "$src" --wrap-mode=nodownload --prefix="$work/private" \
        --libdir=lib --buildtype=release -Dauto_features=disabled -Dsession-managers=[] \
        -Dspa-plugins=enabled -Daudioconvert=enabled -Dsupport=enabled
fi
ninja -j6 -C "$work/build" src/pipewire/libpipewire-0.3.so.0.1612.0 \
    src/modules/libpipewire-module-{access,adapter,client-node,link-factory,metadata,protocol-native,spa-node-factory}.so \
    spa/plugins/{audioconvert/libspa-audioconvert,audiomixer/libspa-audiomixer,support/libspa-support}.so
cp target/d5/steady/{shoal,probe,verify,sum} "$work/"
# Preserve env_clear and peer PID checks. Only the copied private binary
# gets this exec launcher. The manager passes its existing connected socket.
cat > "$work/shoal-ladspa" <<'EOF'
#!/bin/bash
set -eu
base=${0%/*}
if [[ ${SHOAL_D5_CHILD:-} == 1 ]]; then
    [[ $HOME == /tmp/shoal-* && $HOME == "$XDG_RUNTIME_DIR" && $HOME == "$PIPEWIRE_CONFIG_DIR" ]]
    export EDGE_LOG=1 TMPDIR="$HOME"
    export LD_LIBRARY_PATH="$base/build/src/pipewire" SPA_PLUGIN_DIR="$base/build/spa/plugins" PIPEWIRE_MODULE_DIR="$base/build/src/modules"
fi
exec "$base/../steady/shoal-ladspa" "$@"
EOF
chmod 700 "$work/shoal-ladspa"
