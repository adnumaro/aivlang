#!/bin/bash
# Replay the escapes of the Aiv UI library that were open when it was written.
# replay.sh judges a Kit. This one judges packages/ui of this checkout, with
# the JavaScript and ARM64 Kits, a local Chromium and Docker.
# Exit 1 while any case is still open.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p target
dir=$(mktemp -d "$PWD/target/escapes-ui.XXXXXXXX")
trap 'rm -r "$dir"' EXIT
open=0 closed=0
closed() { echo "closed   $1"; closed=$((closed+1)); }
still() { echo "open     $1 · $2"; open=$((open+1)); }

stage() {
    mkdir -p "$dir/$1/src"
    cp bench/ui/activation/src/domain.aivl "$dir/$1/src/"
    cp "bench/escapes/ui/$1.aivl" "$dir/$1/src/app.aivl"
    echo 'entry = "app"' > "$dir/$1/aiv.toml"
    bin/aivk form modules/app --project "$dir/$1" "exports=main,start,view,draw,receive${2:-}" imports=ui,compose,design,layout,domain calls=any >/dev/null
    bin/aivk form modules/domain --project "$dir/$1" exports=none >/dev/null
    bash packages/ui/install.sh "$dir/$1" >/dev/null
}

stage thin ,told
bin/javascript/aivk build "$dir/thin" --target javascript >/dev/null
node packages/ui/web/pack.mjs "$dir/thin" bench/ui/activation/edges/profile.json "$dir/thin/index.html" --bare >/dev/null
# The key of the control, its size and the screen.
for screen in '1 4x40 501 0.9 zoom' '2 4x40 412 0.9' '3 1x40 501 1'; do
    read -r key size width scale zoom <<< "$screen"
    answer=$(node bench/escapes/ui/thin.mjs "$dir/thin" "$key" "$width" "$scale" $zoom)
    name="U8a $size alone, window $width, scale $scale"
    if [[ $answer == closed ]]; then closed "$name"; else still "$name" "$answer"; fi
done

stage panels
bash bench/ui/frame/build.sh "$dir/panels" "$dir/panels.elf" >/dev/null 2>&1
status=0
bash bench/ui/frame/run.sh "$dir/panels.elf" </dev/null >"$dir/frame" 2>"$dir/note" || status=$?
if [[ $status -eq 0 || -s "$dir/note" && $status -ne 139 ]]; then closed "U8b 60,000 panels"; else still "U8b 60,000 panels" "status $status, $(wc -c < "$dir/frame" | tr -d ' ') bytes of frame and no line"; fi

echo "$closed closed, $open open"
[[ $open -eq 0 ]]
