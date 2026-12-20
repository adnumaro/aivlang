#!/bin/sh
# Replay frozen answers against their exact changes and a separate Aiv rule.
set -eu
cd "$(dirname "$0")"
kit=../../bin/aivk
shasum -a 256 -c frozen.sha256
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for project in candidate reference empty; do
    mkdir -p "$work/$project/src"
    cp old/aiv.toml "$work/$project/aiv.toml"
done
cp reference-first.aivl "$work/reference/src/main.aivl"
# An all-false implementation lets the Kit check every bit against the
# separate Aiv reference without implementing the product rule in the runner.
sed '/^visible /q' old/src/main.aivl > "$work/empty/src/main.aivl"
printf '  False\n' >> "$work/empty/src/main.aivl"
# This harness rebinds a frozen public test to the current Kit for replay.
# A release controller must retain the approved pin independently.
pin() {
    "$kit" ticket main.visible "$1" | jq -er .base
}
jq --arg base "$(pin old)" '.baseline_base = $base' review.json > "$work/changes.json"
jq --arg base "$(pin "$work/reference")" '.baseline_base = $base | .allow=[] | .deny=[]' review.json > "$work/full.json"
jq -e --arg base "$(pin "$work/empty")" --arg bits "$(cat answers.txt)" '
    if ($bits | test("^[01]{256}$")) then
        .baseline_base = $base | .deny=[] |
        .allow=[range(256) as $i | select($bits[$i:$i+1]=="1") |
            [128,64,32,16,8,4,2,1] | map((($i / . | floor) % 2) == 1)]
    else error("Expected 256 decisions") end' review.json > "$work/table.json"
"$kit" witness main.visible "$work/reference" --against "$work/empty" --expect "$work/table.json" > "$work/table-result"
jq -e '.cases == 256 and .newly_allowed == 63 and .expectation.status == "match"' "$work/table-result" >/dev/null
echo "reference · answers.txt · 256/256"
"$kit" witness main.visible "$work/reference" --against old --expect "$work/changes.json" |
    jq -e '.cases == 256 and .newly_allowed == 24 and .newly_denied == 1 and .expectation.status == "match"' >/dev/null

for name in one-first two-first two-repair; do
    cp "$name.aivl" "$work/candidate/src/main.aivl"
    "$kit" check "$work/candidate"
    for mode in changes full; do
        against=old
        if [ "$mode" = full ]; then against="$work/reference"; fi
        if "$kit" witness main.visible "$work/candidate" --against "$against" --expect "$work/$mode.json" >"$work/out" 2>"$work/error"; then
            if [ "$name" = two-first ]; then
                echo "$name · $mode · expected the recorded mismatch" >&2
                exit 1
            fi
            test ! -s "$work/error"
            jq -e '.ok and .cases == 256 and .expectation.status == "match"' "$work/out" >/dev/null
            echo "$name · $mode · 256/256"
        else
            if ! { test "$name" = two-first && test ! -s "$work/out" &&
                jq -e '.code == "W007" and .details.cases == 256 and .details.missing == 0 and
                   .details.unexpected == 1 and .details.first_unexpected.inputs ==
                   [false,false,true,true,true,true,false,false]' "$work/error" >/dev/null; }; then
                echo "$name · $mode · unexpected failure" >&2
                cat "$work/error" >&2
                exit 1
            fi
            echo "$name · $mode · 255/256 · W007"
        fi
    done
done
