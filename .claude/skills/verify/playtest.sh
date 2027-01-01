#!/usr/bin/env bash
# Builds the game and runs scripted play-tests side by side, in a temporary
# folder so that menu_flow.ron doesn't save into this repo's replays/.
#
#   playtest.sh                    # all of assets/scripts
#   playtest.sh my_script.ron ...  # these instead
#
# Prints each script's checks and end-state hash; exits 1 if any script fails.
# PLAYTEST_LIMIT: seconds before a stuck game is killed (default 180).
# PLAYTEST_JOBS: games to run at once (default 4).
set -u
repo=$(cd "$(dirname "$0")/../../.." && pwd)
limit=${PLAYTEST_LIMIT:-180}
jobs=${PLAYTEST_JOBS:-4}

scripts=()
for s in "$@"; do
    [ -f "$s" ] || { echo "no such script: $s" >&2; exit 2; }
    scripts+=("$(cd "$(dirname "$s")" && pwd)/$(basename "$s")")
done
[ $# -gt 0 ] || scripts=("$repo"/assets/scripts/*.ron)

(cd "$repo" && cargo build --quiet -p game) || exit 1
out=$(mktemp -d "${TMPDIR:-/tmp}/playtest.XXXXXX")
# A copy, so that a rebuild meanwhile can't change what is being tested.
cp "$repo/target/debug/battle-sim" "$out/"
export BATTLE_ASSETS="$repo/assets"

run() { # name script
    mkdir "$out/$1" && cd "$out/$1" || return 1
    ../battle-sim --mute --input-script "$2" --script-out . >log.txt 2>&1 &
    local game=$! waited=0
    while kill -0 $game 2>/dev/null; do
        if [ $waited -ge "$limit" ]; then
            kill $game
            echo "FAIL: killed after ${limit}s" >>log.txt
            break
        fi
        sleep 1
        waited=$((waited + 1))
    done
    wait $game
}

# A few at a time: each game wants the GPU and several cores.
names=() running=()
for i in "${!scripts[@]}"; do
    names+=("$i-$(basename "${scripts[$i]}" .ron)")
done
worker() { # takes the next script nobody has claimed until none is left
    for i in "${!scripts[@]}"; do
        mkdir "$out/claim-$i" 2>/dev/null || continue
        if (run "${names[$i]}" "${scripts[$i]}"); then touch "$out/claim-$i/passed"; fi
    done
}
for _ in $(seq "$jobs"); do
    worker 2>/dev/null &
    running+=($!)
done
wait "${running[@]}"

status=0
for i in "${!names[@]}"; do
    # The game runs on without what a broken shader draws.
    if grep -q 'shader error\|failed to create shader module' "$out/${names[$i]}/log.txt"; then rm -f "$out/claim-$i/passed"; fi
    if [ -e "$out/claim-$i/passed" ]; then result=PASS; else result=FAIL status=1; fi
    echo "== $result ${names[$i]}"
    grep -E 'FAIL|panicked|shader error|failed to create shader module|end state|passed,' "$out/${names[$i]}/log.txt"
    rm -r "$out/claim-$i"
done
echo "logs, reports and screenshots: $out"
exit $status
