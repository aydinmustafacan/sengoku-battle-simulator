#!/usr/bin/env bash
# Takes pictures of the 3D view from fixed places, to compare before and after
# a change to how the game looks.
#
#   tools/views.sh OUT [VIEW...]      # all views, or only these
#
# GAME: the binary (default: builds the dev one). BATTLE_ASSETS: other assets,
# such as those of a worktree at the base commit. VIEWS_JOBS: how many at once.
# The battle runs in real time, so soldiers stand a little differently each run.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
out=${1:?usage: tools/views.sh OUT [VIEW...]}
shift
mkdir -p "$out"
if [ -z "${GAME:-}" ]; then
    (cd "$repo" && cargo build --quiet -p game)
    GAME=$repo/target/debug/battle-sim
fi
export BATTLE_ASSETS=${BATTLE_ASSETS:-$repo/assets}

views() {
    cat <<'LIST'
forest      --map forest_hills --focus 500,440 --dist 45 --pitch 0.25 --after 5
inwood      --map forest_hills --focus 500,470 --dist 14 --pitch 0.15 --after 5
field       --map open_plains --focus 480,420 --dist 170 --pitch 0.45 --after 5
meadow      --map open_plains --focus 600,330 --dist 22 --pitch 0.16 --after 5
melee       --map open_plains --melee --focus 500,500 --dist 45 --pitch 0.35 --after 14
close       --map open_plains --melee --follow --dist 9 --pitch 0.2 --after 14
river       --map river_crossing --focus 520,475 --dist 60 --pitch 0.3 --after 5
bridge      --map river_crossing --focus 520,478 --dist 34 --pitch 0.25 --yaw 0.9 --after 5
paddies     --map river_crossing --focus 450,430 --dist 42 --pitch 0.25 --after 5
nagashino   --map shitara_plain --focus 500,340 --dist 45 --pitch 0.22 --yaw 0.5 --after 5
village     --map sekigahara --focus 362,520 --dist 55 --pitch 0.28 --yaw 0.5 --after 5
pass        --map mountain_pass --focus 484,446 --dist 50 --pitch 0.25 --yaw 0.4 --after 5
hamlet      --map okehazama --focus 446,766 --dist 50 --pitch 0.3 --after 5
dusk        --map open_plains --melee --dusk --focus 500,500 --dist 50 --pitch 0.25 --after 12
night       --map open_plains --melee --night --focus 500,500 --dist 45 --pitch 0.3 --after 12
rain        --map open_plains --melee --weather rain --focus 500,500 --dist 45 --pitch 0.3 --after 12
fog         --map forest_hills --weather fog --focus 500,440 --dist 45 --pitch 0.25 --after 5
spring      --map open_plains --season spring --focus 150,480 --dist 60 --pitch 0.15 --yaw 0.3 --after 5
autumn      --map forest_hills --season autumn --focus 500,390 --dist 45 --pitch 0.15 --yaw 0.2 --after 5
winter      --map river_crossing --season winter --focus 520,470 --dist 45 --pitch 0.25 --yaw 0.4 --after 5
snow        --map mountain_pass --season winter --weather rain --melee --focus 500,560 --dist 45 --pitch 0.2 --after 12
castle      --map open_plains --focus 620,985 --dist 25 --pitch 0.06 --after 5
temple      --map shitara_plain --focus 620,985 --dist 25 --pitch 0.06 --after 5
camp        --map open_plains --focus 500,1020 --dist 24 --pitch 0.30 --after 5
houses      --map okehazama --focus 446,960 --dist 60 --pitch 0.2 --after 5
guns        --map shitara_plain --melee --follow --dist 40 --pitch 0.25 --after 25
volley      --map open_plains --melee --focus 440,500 --dist 34 --pitch 0.2 --after 13
riders      --map open_plains --melee --unit cavalry --dist 8 --pitch 0.12 --yaw 0.9 --after 4
general     --map open_plains --melee --unit hatamoto --dist 8 --pitch 0.12 --yaw 0.9 --after 4
horsewalk   --map open_plains --melee --walk --army yari_cavalry --unit cavalry --dist 9 --pitch 0.06 --yaw 1.57 --after 7
horseside   --map open_plains --melee --army yari_cavalry --unit cavalry --dist 9 --pitch 0.06 --yaw 1.57 --after 3
horsecharge --map open_plains --melee --army yari_cavalry,katana_cavalry --focus 440,500 --dist 20 --pitch 0.12 --yaw 0.6 --after 4
horsefallen --map open_plains --melee --army yari_cavalry,katana_cavalry --focus 430,496 --dist 20 --pitch 0.6 --after 30
horsestray  --map open_plains --melee --army yari_cavalry,katana_cavalry --focus 400,590 --dist 45 --pitch 0.2 --after 36
horsecoats  --map open_plains --melee --walk --army yari_cavalry --unit cavalry --dist 13 --pitch 0.35 --yaw 1.2 --after 2
horsemid    --map open_plains --melee --army yari_cavalry,katana_cavalry --focus 500,500 --dist 70 --pitch 0.3 --after 4
horsefar    --map open_plains --melee --army yari_cavalry,katana_cavalry --focus 500,500 --dist 150 --pitch 0.4 --after 4
samurai     --map open_plains --melee --unit katana --dist 5 --pitch 0.1 --yaw 2.6 --after 4
footmarch   --map open_plains --melee --walk --army katana_samurai --focus 530,509 --dist 2.5 --pitch 0.05 --yaw 5.6 --after 3
footline    --map open_plains --melee --walk --unit katana --dist 22 --pitch 0.2 --yaw 2.6 --after 3
footfight   --map open_plains --melee --army katana_samurai,yari_ashigaru --unit katana --dist 7 --pitch 0.15 --yaw 1.57 --after 16
footworn    --map open_plains --melee --walk --army yari_ashigaru,katana_samurai,naginata_monk --focus 530,509 --dist 2.5 --pitch 0.05 --yaw 5.6 --worn 0.8 --after 3
footmid     --map open_plains --melee --army katana_samurai,yari_ashigaru --focus 500,500 --dist 80 --pitch 0.3 --after 14
footfar     --map open_plains --melee --army katana_samurai,yari_ashigaru --focus 500,500 --dist 150 --pitch 0.4 --after 14
foothill    --map mountain_pass --melee --army katana_samurai --unit katana --dist 6 --pitch 0.1 --yaw 1.9 --after 5
footrain    --map open_plains --melee --army naginata_monk,naginata_samurai --weather rain --unit naginata --dist 7 --pitch 0.15 --yaw 1.9 --after 16
fire        --map sekigahara --burn --focus 362,520 --dist 55 --pitch 0.22 --yaw 0.5 --after 58
nightfire   --map sekigahara --burn --night --focus 362,520 --dist 50 --pitch 0.28 --yaw 0.5 --after 60
siege       --map castle_fushimi --focus 500,740 --dist 110 --pitch 0.3 --yaw 0.4 --after 5
siegegate   --map castle_fushimi --focus 500,700 --dist 40 --pitch 0.2 --yaw 0.3 --after 5
siegewall   --map castle_fushimi --focus 440,690 --dist 16 --pitch 0.12 --yaw 0.35 --after 5
siegekeep   --map castle_fushimi --focus 500,830 --dist 75 --pitch 0.12 --yaw 0.4 --after 5
siegetower  --map castle_fushimi --focus 380,706 --dist 34 --pitch 0.18 --yaw -0.6 --after 5
siegegreat  --map castle_great --focus 600,860 --dist 190 --pitch 0.4 --yaw 0.4 --after 5
siegenight  --map castle_fushimi --night --focus 500,740 --dist 110 --pitch 0.3 --yaw 0.4 --after 5
siegeyard   --map castle_fushimi --focus 440,785 --dist 45 --pitch 0.3 --yaw 0.4 --after 5
siegefires  --map castle_fushimi --night --focus 440,775 --dist 45 --pitch 0.3 --yaw 0.4 --after 5
siegedusk   --map castle_hill_fort --dusk --focus 400,600 --dist 80 --pitch 0.35 --yaw 0.3 --after 5
siegeworn   --map castle_fushimi --worn 0.4 --focus 500,740 --dist 80 --pitch 0.25 --yaw 0.4 --after 5
siegewreck  --map castle_fushimi --worn 0.75 --focus 500,700 --dist 45 --pitch 0.2 --yaw 0.3 --after 5
siegelast   --map castle_great --worn 0.75 --focus 600,960 --dist 75 --pitch 0.2 --yaw 0.4 --after 5
siegesnow   --map castle_fushimi --season winter --focus 500,740 --dist 110 --pitch 0.3 --yaw 0.4 --after 5
siegefire   --map castle_fushimi --ablaze 0.8 --focus 500,700 --dist 60 --pitch 0.2 --yaw 0.3 --after 14
siegeblaze  --map castle_fushimi --ablaze 0.95 --focus 500,830 --dist 75 --pitch 0.12 --yaw 0.4 --after 20
siegeembers --map castle_fushimi --dusk --ablaze 0.8 --focus 440,785 --dist 50 --pitch 0.28 --yaw 0.4 --after 20
siegeinferno --map castle_great --night --ablaze 0.9 --focus 600,880 --dist 130 --pitch 0.3 --yaw 0.4 --after 20
siegefall   --map castle_fushimi --topple 10 --focus 500,700 --dist 45 --pitch 0.2 --yaw 0.3 --after 11.6
siegekeepfall --map castle_fushimi --ablaze 0.9 --topple 12 --focus 500,830 --dist 75 --pitch 0.12 --yaw 0.4 --after 13.8
siegebreach --map castle_fushimi --topple 4 --focus 440,690 --dist 26 --pitch 0.18 --yaw 0.35 --after 20
siegeruins  --map castle_fushimi --ablaze 0.9 --topple 8 --focus 470,760 --dist 70 --pitch 0.3 --yaw 0.4 --after 40
siegescars  --map castle_fushimi --worn 0.5 --focus 440,690 --dist 20 --pitch 0.12 --yaw 0.35 --after 5
siegecrew   --map castle_fushimi --ablaze 0.35 --focus 452,706 --dist 5 --pitch 0.6 --yaw 2.8 --after 9
hills       --map open_plains --focus 200,600 --dist 90 --pitch 0.08 --yaw 0.8 --after 5
LIST
}

take() { # name flags...
    local name=$1
    shift
    # Bevy sometimes hangs while it quits, with the picture already saved.
    perl -e 'alarm shift; exec @ARGV' 90 "$GAME" --quick --3d --spectate --mute --seed 7 --budget 9000 --offscreen 1600x900 "$@" ${VIEWS_FLAGS:-} \
        --screenshot "$out/$name.png" >"$out/$name.log" 2>&1 </dev/null
    # A shader that fails to compile only leaves things out of the picture.
    if [ -s "$out/$name.png" ] && ! grep -q "failed to process shader\|Shader validation error\|failed to create shader module" "$out/$name.log"; then
        rm "$out/$name.log"
    else
        echo "FAIL $name: see $out/$name.log"
    fi
}

running=0
while read -r name flags; do
    if [ $# -gt 0 ] && [[ " $* " != *" $name "* ]]; then continue; fi
    rm -f "$out/$name.png"
    # shellcheck disable=SC2086
    take "$name" $flags &
    running=$((running + 1))
    [ $((running % ${VIEWS_JOBS:-4})) -ne 0 ] || wait
done < <(views)
wait
echo "$out"
