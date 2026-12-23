#!/bin/bash
# From this machine's accepted M5 / D5 reference assets and local plugin set.
# Never install under a user prefix or use a desktop audio connection.
set -euo pipefail
cd "$(dirname "$0")/../.."
umask 077
export PYTHONDONTWRITEBYTECODE=1
export SHOAL_INSTALLED_TEST
mkdir -p target
SHOAL_INSTALLED_TEST=$(mktemp -d "$PWD/target/qualification-XXXXXXXX")
out=$SHOAL_INSTALLED_TEST
echo "$out"
backup=$(realpath "${1:?path to the verified migration backup}")
cp -r "${SHOAL_TEST_KIT:-target/studio-kit}" "$out/kit"
"$out/kit/install" --prefix "$out/prefix"
cli="$out/prefix/bin/shoal"
bin=$(dirname "$(realpath "$cli")")
mkdir "$out/release"
ln -s "$bin/shoal-engine" "$out/release/shoal"
ln -s "$bin/shoal-ladspa" "$out/release/shoal-ladspa"
ln -s "$bin/shoal-engine" "$out/shoal"
ln -s "$bin/shoal-ladspa" "$out/shoal-ladspa"
cc -O2 tests/owner/gain.c -o "$out/gain" -ldl
cc -O2 -DVOICE_GAIN tests/owner/reference.c -o "$out/reference" -ldl -lm
cc -O3 tests/owner/long.c -o "$out/long" -lm
cc -O3 tests/owner/lag.c -o "$out/lag" -lm
cc -O2 -Wall -Werror -DSHOAL_D5_TIMINGS -DSHOAL_D5_TRACE -DSHOAL_OWNER_SIGNAL tests/d5/probe.c $(pkg-config --cflags --libs libpipewire-0.3) -o "$out/probe"
python tests/owner/studio.py
python tests/production/status.py "$cli"
python tests/production/migrate.py "$cli" "$backup"
python tests/production/attach.py "$cli"
python tests/production/lifecycle.py "$cli"
python tests/production/retirement.py "$cli"
python tests/production/restart.py
python tests/production/virtual_service.py
python tests/production/degraded.py
python tests/production/routing.py
python tests/production/headroom.py
for mode in control supervised; do
    python tests/owner/signal_check.py "$mode"
    python tests/owner/score.py "$mode"
done
for kind in 1 2 3; do
    python tests/owner/faults.py "$kind" "fault-$kind"
    python tests/owner/replay_fault.py "fault-$kind"
done
if [[ ${2:-} == soak ]]; then
    python tests/owner/signal_check.py soak
    python tests/owner/long.py
fi
