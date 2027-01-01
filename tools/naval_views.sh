#!/usr/bin/env bash
# Takes pictures of battles at sea from fixed places, to compare before and
# after a change to how they look. `views.sh` does the same on land.
#
#   tools/naval_views.sh OUT [VIEW...]      # all views, or only these
#
# Fails on a shader that doesn't compile, too: the game then runs on without
# whatever it draws, and no test notices.
#
# Each battle is run forward to the same tick and then goes at normal speed for
# some seconds, longer where smoke has to gather. Two builds with the same rules
# show the same moment, nearly to the pixel. Battles in other weather or at
# night take another course: look at who burns.
#
# GAME: the binary (default: builds the dev one). BATTLE_ASSETS: other assets,
# such as those of a worktree at the base commit. VIEWS_JOBS: how many at once.
# VIEWS_GRAPHICS: a preset (default medium, not what this player chose).
# Medium mirrors ships and land only in clear weather and not at night, low never.
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
out=${1:?usage: tools/naval_views.sh OUT [VIEW...]}
shift
mkdir -p "$out"
out=$(cd "$out" && pwd)
if [ -z "${GAME:-}" ]; then
    (cd "$repo" && cargo build --quiet -p game)
    GAME=$repo/target/debug/battle-sim
fi
export BATTLE_ASSETS=${BATTLE_ASSETS:-$repo/assets}

first=1_kizugawaguchi_1576
second=2_kizugawaguchi_1578
views() { # name, scenario or --map=, tick, flags
    cat <<LIST
fleet       $first  900  --unit sekibune --dist 85 --pitch 0.22 --yaw 0.7 --after 6
boat        $first  1300 --unit kobaya --dist 15 --pitch 0.3 --yaw 0.7 --after 6
hull        $second 1300 --unit tekkosen --dist 42 --pitch 0.18 --yaw 0.8 --after 6
wakes       $first  900  --unit sekibune --dist 130 --pitch 0.75 --yaw 0.7 --after 6
wake        $first  900  --unit kobaya --dist 42 --pitch 0.4 --yaw 2.4 --after 6
fire        $first  6400 --unit 18 --dist 60 --pitch 0.22 --yaw 0.6 --after 14
shallows    $second 900  --focus 1080,1050 --dist 260 --pitch 0.5 --yaw 0.3 --after 6
beach       $second 900  --focus 1080,1335 --dist 28 --pitch 0.4 --yaw 1.2 --after 11
island      --map=island_strait 300 --focus 560,585 --dist 90 --pitch 0.14 --yaw 0.0 --after 6
splash      $second 3220 --unit 23 --dist 22 --pitch 0.2 --yaw 0.5 --after 6
damage      $second 4440 --unit 11 --dist 45 --pitch 0.35 --yaw 3.6 --after 12
melee       $first  6400 --unit 18 --dist 190 --pitch 0.35 --yaw 0.6 --after 14
rings       $second 3220 --unit 23 --dist 45 --pitch 0.45 --yaw 0.5 --after 7
soot        $first  10000 --unit 18 --dist 130 --pitch 0.6 --yaw 0.6 --after 14
slick       $second 8000 --unit 11 --dist 200 --pitch 0.6 --yaw 3.6 --after 12
dusk        $second 900  --unit tekkosen --dist 60 --pitch 0.14 --yaw 2.2 --dusk --after 6
mirror      $first  900  --unit sekibune --dist 55 --pitch 0.12 --yaw 1.9 --after 6
night       $first  900  --unit sekibune --dist 85 --pitch 0.22 --yaw 0.7 --night --after 6
nighthull   $second 1300 --unit tekkosen --dist 42 --pitch 0.18 --yaw 0.8 --night --after 6
nightfire   $first  6400 --unit 18 --dist 75 --pitch 0.25 --yaw 0.6 --night --after 14
rain        $first  900  --unit sekibune --dist 60 --pitch 0.2 --yaw 0.7 --weather rain --after 6
storm       $first  900  --unit sekibune --dist 38 --pitch 0.09 --yaw 1.9 --weather rain --after 6
nightrain   $first  900  --unit sekibune --dist 60 --pitch 0.2 --yaw 0.7 --weather rain --night --after 6
fog         $first  900  --unit sekibune --dist 60 --pitch 0.2 --yaw 0.7 --weather fog --after 6
snow        $first  900  --unit sekibune --dist 60 --pitch 0.2 --yaw 0.7 --weather rain --season winter --after 6
LIST
}

take() { # name scenario tick flags...
    local name=$1 scenario=$2 tick=$3 flags="" game
    shift 3
    for f in "$@"; do flags+="\"$f\", "; done
    # A scenario, or a map for a battle that is none.
    local battle="\"--naval-scenario\", \"$scenario\""
    [[ "$scenario" != --map=* ]] || battle="\"--naval\", \"--map\", \"${scenario#--map=}\""
    cat >"$out/$name.ron" <<RON
(
    name: "$name",
    launch: [$battle, "--spectate", "--3d", $flags"--graphics", "${VIEWS_GRAPHICS:-medium}",
        "--offscreen", "1600x900", "--screenshot", "$out/$name.png"],
    window: Some((640, 360)),
    steps: [Key("Enter"), Require(Phase(Battle)), RunTicks($tick), SetSpeed(1), Wait(60)],
)
RON
    perl -e 'alarm shift; exec @ARGV' 150 "$GAME" --mute --input-script "$out/$name.ron" --script-out "$out/$name.out" \
        >"$out/$name.log" 2>&1 </dev/null &
    game=$!
    # Bevy sometimes hangs while it quits, with the picture already saved.
    while kill -0 $game 2>/dev/null; do
        if [ -s "$out/$name.png" ]; then
            sleep 1
            kill -9 $game 2>/dev/null || true
        fi
        sleep 0.5
    done
    wait $game 2>/dev/null || true
    if [ -s "$out/$name.png" ] && ! grep -qE 'shader error|panicked' "$out/$name.log"; then
        rm -rf "$out/$name.log" "$out/$name.ron" "$out/$name.out"
    else
        echo "FAIL $name: see $out/$name.log"
        touch "$out/failed"
    fi
}

running=0
rm -f "$out/failed"
while read -r name rest; do
    if [ $# -gt 0 ] && [[ " $* " != *" $name "* ]]; then continue; fi
    rm -f "$out/$name.png"
    # shellcheck disable=SC2086
    take "$name" $rest 2>/dev/null &
    running=$((running + 1))
    [ $((running % ${VIEWS_JOBS:-4})) -ne 0 ] || wait
done < <(views)
wait
echo "$out"
if [ -e "$out/failed" ]; then
    rm "$out/failed"
    exit 1
fi
