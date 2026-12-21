#!/bin/sh
# Run every stored reading over the same 160 situations, then the programs that keep them alive.
# Work stays in a fresh temporary folder that the system clears.
set -eu
cd "$(dirname "$0")"
kit=$PWD/../../bin/aivk
shasum -a 256 -c frozen.sha256
work=$(mktemp -d)

run() {
    "$kit" check "$1" > /dev/null
    "$kit" run "$1"
}

reading() {
    cp -R grid "$work/$1"
    cp "$2" "$work/$1/src/rule.aivl"
    printf '%s %s\n' "$1" "$(run "$work/$1")" >> "$work/outcomes.txt"
}

for name in opus-1 opus-2 sonnet-1 sonnet-2 haiku-1 haiku-2; do
    jq -r .code "answers/$name.json" > "$work/$name.aivl"
    reading "$name" "$work/$name.aivl"
done
reading moves-opus moves-opus.aivl
reading moves-sonnet inverted/src/inverted.aivl
cmp outcomes.txt "$work/outcomes.txt"

for program in live inverted; do
    cp -R "$program" "$work/$program"
    src=$work/$program/src
    cp grid/src/domain.aivl "$src/domain.aivl"
    cp "$work/opus-1.aivl" "$src/opus.aivl"
    cp "$work/sonnet-1.aivl" "$src/sonnet_a.aivl"
    cp "$work/sonnet-2.aivl" "$src/sonnet_b.aivl"
    cp "$work/haiku-1.aivl" "$src/haiku_a.aivl"
    cp "$work/haiku-2.aivl" "$src/haiku_b.aivl"
    run "$work/$program" > "$work/$program.txt"
    cmp "$program.txt" "$work/$program.txt"
done

# Only the six readings written in Aiv. Count the situations where all of them answer alike.
agree=$(jq -Rnr '[inputs | split(" ") | select(.[0] | startswith("moves") | not) | .[1] | explode] as $r |
    [range($r[0] | length) as $i | [$r[][$i]] | unique | length] |
    "\(map(select(. == 1)) | length) of \(length)"' outcomes.txt)
echo "The six readings agree in $agree situations."
[ "$agree" = "153 of 160" ]
cat live.txt
