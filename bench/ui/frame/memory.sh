#!/bin/bash
# Fill the memory of an ARM64 program and look at how it stops.
# Usage: memory.sh [KIND COUNT] prints how many frames of a session fit.
# KIND is bare or mixed for buttons that overlap, and apart for a grid.
set -euo pipefail
cd "$(dirname "$0")/../../.."
[[ $# == 0 || $# == 2 ]] || { echo 'Usage: bash bench/ui/frame/memory.sh [bare|mixed|apart COUNT]' >&2; exit 2; }
mkdir -p target
dir=$(mktemp -d "$PWD/target/ui-memory.XXXXXXXX")
trap 'rm -r "$dir"' EXIT
mkdir "$dir/src"
cp bench/ui/activation/src/domain.aivl "$dir/src/"
sed "s/^kind = .*/kind = \"${1:-bare}\"/; s/^count = .*/count = ${2:-200}/" bench/ui/frame/memory/app.aivl > "$dir/src/app.aivl"
echo 'entry = "app"' > "$dir/aiv.toml"
bin/aivk form modules/app --project "$dir" exports=main,start,view,draw,receive imports=ui,compose,design,layout,domain calls=any >/dev/null
bin/aivk form modules/domain --project "$dir" exports=none >/dev/null
bash packages/ui/install.sh "$dir" >/dev/null
bash bench/ui/frame/build.sh "$dir" "$dir/full.elf" >/dev/null 2>&1 || { echo "The fixture did not build" >&2; exit 1; }

bytes=1507920 status=0
for i in {1..64}; do echo '9999 9999'; done > "$dir/taps"
bash bench/ui/frame/run.sh "$dir/full.elf" < "$dir/taps" > "$dir/stream" 2> "$dir/note" || status=$?
size=$(wc -c < "$dir/stream")
test "$((size%bytes))" -eq 0 || { echo "The last frame is not whole" >&2; exit 1; }
frames=$((size/bytes))
if [[ $# == 2 ]]; then echo "$2 $1 controls: $frames of 65 frames, status $status"; exit; fi
test "$status" -eq 120
test "$frames" -gt 0
test "$(cat "$dir/note")" = 'Out of memory. An Aiv process on ARM64 can hold 128 MiB.'
# No tap touched a control, so each whole frame must equal the first.
head -c "$bytes" "$dir/stream" > "$dir/first"
tail -c "$bytes" "$dir/stream" | cmp - "$dir/first"
echo "The program stopped with status 120 after $frames whole frames and said why."
