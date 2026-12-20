#!/bin/sh
# Replay the three first answers without asking a new author.
set -eu
cd "$(dirname "$0")/../.."
kit=bin/aivk
data=bench/pipes/first
work=$(mktemp -d)
trap 'rm -f "$work/card" "$work/out" "$work/err" "$work/source" "$work/expected"; rmdir "$work"' EXIT
"$kit" teach --pipe --conditions=guard > "$work/card"
cmp "$work/card" "$data/focused-lesson.txt"
"$kit" teach --single --function --pipe --conditions=guard --print > "$work/card"
cmp "$work/card" "$data/expanded-lesson.txt"
if "$kit" single --check --json < "$data/no-lesson.txt" > "$work/out" 2> "$work/err"; then
    echo "Expected the original unguided answer to fail." >&2
    exit 1
fi
test ! -s "$work/out"
grep -q '"code":"P007"' "$work/err"
echo "No lesson: reproduced P007"
for name in focused expanded; do
    for input in 3 0 9; do
        expected=bad
        if test "$input" = 3; then
            cp "$data/$name.txt" "$work/source"
            expected=ok
        else
            sed "s/^main!Print = 3 |>/main!Print = $input |>/" "$data/$name.txt" > "$work/source"
        fi
        printf '%s\n' "$expected" > "$work/expected"
        "$kit" single < "$work/source" > "$work/out" 2> "$work/err"
        test ! -s "$work/err"
        cmp "$work/expected" "$work/out"
    done
    echo "$name: three outputs verified"
done
