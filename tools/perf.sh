#!/usr/bin/env bash
# Fails if a battle of 8,000 soldiers takes longer than 16.6 ms a frame at
# 3200x1800, the game's window on a Retina screen. Three viewpoints are on the
# map with the most trees, nine at castles, one of them by night, one badly damaged, two on fire and one
# falling down, the others at landmarks. Six more are at sea, with
# the larger historical fleets. One, `riders`, is among 3,000 horsemen instead,
# whose models have twice the triangles. The target machine is an
# M1 Pro; run it there, with no other heavy program open. CI can't: its
# machines have other GPUs and their timings vary too much.
#
#   tools/perf.sh              # the gate, about 12 seconds a viewpoint
#   tools/perf.sh effects      # or another --render-bench table
#
# PERF_SIZE: another size, such as 1920x1080. PERF_VIEWS: only these
# viewpoints, as in "far bridge". PERF_BINARY: a binary that is already built.
set -euo pipefail
cd "$(dirname "$0")/.."
bench=${1:-gate}
size=${PERF_SIZE:-3200x1800}
[ -n "${PERF_BINARY:-}" ] || cargo build --release --quiet -p game
status=0
for view in far:640,500:110:0.4:forest_hills close:640,480:25:0.3:forest_hills forest:500,440:22:0.25:forest_hills \
    bridge:520,478:60:0.3:river_crossing hamlet:600,450:60:0.3:sekigahara fence:600,340:60:0.3:shitara_plain pass:500,446:60:0.3:mountain_pass \
    riders:440,500:22:0.25:open_plains:"--army yari_cavalry,katana_cavalry,bow_cavalry" \
    siege:500,740:110:0.3:castle_fushimi siegewall:500,700:40:0.2:castle_fushimi siegekeep:500,830:75:0.12:castle_fushimi \
    siegegreat:600,860:190:0.4:castle_great siegenight:440,775:45:0.3:castle_fushimi:--night siegeworn:500,740:80:0.3:castle_fushimi:"--worn 0.75" \
    siegefire:500,740:80:0.3:castle_fushimi:"--ablaze 0.9" siegeinferno:600,860:190:0.4:castle_great:"--ablaze 0.9 --night" \
    siegefall:500,740:80:0.3:castle_fushimi:"--ablaze 0.9 --topple 4"; do
    IFS=: read -r name focus dist pitch map flags <<<"$view"
    if [ -n "${PERF_VIEWS:-}" ] && [[ " $PERF_VIEWS " != *" $name "* ]]; then continue; fi
    echo "== $name, $size"
    # shellcheck disable=SC2086
    RUST_LOG=error "${PERF_BINARY:-target/release/battle-sim}" --quick --map "$map" --melee --budget 30000 --3d --spectate --mute --seed 7 \
        --focus "$focus" --dist "$dist" --pitch "$pitch" $flags --offscreen "$size" --render-bench "$bench" || status=1
done
for view in sea: seanight:--night searain:"--night --weather rain" seaclose:"--dist 25" seadusk:--dusk seafog:"--weather fog"; do
    IFS=: read -r name flags <<<"$view"
    if [ -n "${PERF_VIEWS:-}" ] && [[ " $PERF_VIEWS " != *" $name "* ]]; then continue; fi
    echo "== $name, $size"
    [[ "$flags" == *--dist* ]] || flags+=" --dist 85"
    # shellcheck disable=SC2086
    RUST_LOG=error "${PERF_BINARY:-target/release/battle-sim}" --naval-scenario 1_kizugawaguchi_1576 --3d --spectate --mute \
        --unit sekibune --pitch 0.22 $flags --offscreen "$size" --render-bench "$bench" || status=1
done
exit $status
