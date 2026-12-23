#!/usr/bin/env bash
# Builds the game and runs scripted play-tests side by side, in a temporary
# folder so that menu_flow.ron doesn't save into this repo's replays/.
#
#   playtest.sh                    # smoke.ron and menu_flow.ron
#   playtest.sh my_script.ron ...  # these instead
#
# Prints each script's checks and end-state hash; exits 1 if any script fails.
# PLAYTEST_LIMIT: seconds before a stuck game is killed (default 180).
set -u
repo=$(cd "$(dirname "$0")/../../.." && pwd)
limit=${PLAYTEST_LIMIT:-180}

scripts=()
for s in "$@"; do
    [ -f "$s" ] || { echo "no such script: $s" >&2; exit 2; }
    scripts+=("$(cd "$(dirname "$s")" && pwd)/$(basename "$s")")
done
[ $# -gt 0 ] || scripts=("$repo/assets/scripts/smoke.ron" "$repo/assets/scripts/menu_flow.ron")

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

pids=() names=()
for i in "${!scripts[@]}"; do
    name="$i-$(basename "${scripts[$i]}" .ron)"
    (run "$name" "${scripts[$i]}") &
    pids+=($!) names+=("$name")
done

status=0
for i in "${!pids[@]}"; do
    if wait "${pids[$i]}"; then result=PASS; else result=FAIL status=1; fi
    echo "== $result ${names[$i]}"
    grep -E 'FAIL|panicked|end state|passed,' "$out/${names[$i]}/log.txt"
done
echo "logs, reports and screenshots: $out"
exit $status
