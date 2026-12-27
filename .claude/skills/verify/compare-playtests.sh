#!/usr/bin/env bash
# Compares the end states of two runs of playtest.sh, given the folders that
# they printed on their last line:
#
#   compare-playtests.sh BEFORE AFTER
#
# Exits 0 if every script ended in the same state, 1 if one didn't, and 2 if
# it can't tell: a script is in only one of the runs, or printed no end state.
set -u
[ $# -eq 2 ] || { echo "usage: $0 BEFORE AFTER" >&2; exit 2; }
for d in "$1" "$2"; do
    ls "$d"/*/log.txt >/dev/null 2>&1 || { echo "no play-tests in '$d'" >&2; exit 2; }
done

# The folders are called NUMBER-SCRIPT; a new script moves the numbers.
scripts() { for log in "$1"/*/log.txt; do basename "$(dirname "$log")"; done | sed 's/^[0-9]*-//' | sort; }
# Tick and hash; the number of frames is no part of the state.
state() {
    for log in "$1"/*/log.txt; do
        name=$(basename "$(dirname "$log")")
        [ "${name#*-}" = "$2" ] && sed -nE 's/.*end state: (tick [0-9]+ hash [0-9a-f]+).*/\1/p' "$log"
    done
}

for d in "$1" "$2"; do
    twice=$(scripts "$d" | uniq -d)
    [ -z "$twice" ] || { echo "'$d' has two scripts called:" $twice >&2; exit 2; }
done

same=0 differ=0 unknown=0
while read -r script; do
    before=$(state "$1" "$script") after=$(state "$2" "$script")
    if [ -z "$before" ] || [ -z "$after" ]; then
        echo "UNKNOWN $script: before '${before:-no end state}', after '${after:-no end state}'"
        unknown=$((unknown + 1))
    elif [ "$before" = "$after" ]; then
        same=$((same + 1))
    else
        echo "DIFFERS $script: before '$before', after '$after'"
        differ=$((differ + 1))
    fi
done < <({ scripts "$1"; scripts "$2"; } | sort -u)

echo "$same the same, $differ different, $unknown unknown"
[ $differ -eq 0 ] || exit 1
[ $unknown -eq 0 ] || exit 2
