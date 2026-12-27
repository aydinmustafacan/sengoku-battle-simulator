#!/usr/bin/env bash
# Fails if a battle of 8,000 soldiers takes longer than 16.6 ms a frame at
# 1080p, from battle-camera distance or close up. The target machine is an M1
# Pro; run it there, with no other heavy program open. CI can't: its machines
# have other GPUs and their timings vary too much.
#
#   tools/perf.sh              # the gate, about 15 seconds a viewpoint
#   tools/perf.sh lods         # or another --render-bench table
set -euo pipefail
cd "$(dirname "$0")/.."
bench=${1:-gate}
[ -n "${PERF_BINARY:-}" ] || cargo build --release --quiet -p game
status=0
for view in "110 m:640,500:110:0.4" "close:640,480:25:0.3"; do
    IFS=: read -r name focus dist pitch <<<"$view"
    echo "== $name"
    RUST_LOG=error "${PERF_BINARY:-target/release/battle-sim}" --quick --melee --budget 30000 --3d --spectate --mute --seed 7 \
        --focus "$focus" --dist "$dist" --pitch "$pitch" --offscreen 1920x1080 --render-bench "$bench" || status=1
done
exit $status
