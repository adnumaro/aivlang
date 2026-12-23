#!/bin/bash
# Opt-in input replay. Keep the fixture out of the shipped pages.
# The browser by default, Linux ARM64 or local Docker with --native.
# --pixels [FRAMES] [FIRST] asks the pixels of random views, eight in a frame.
# --pixels-both does it in Chromium and on ARM64, with both Kits and up to 64 frames.
# --text compares the ink of many texts on both surfaces. It needs both Kits.
# --focus only observes the focus ring of a control that shows a sliver.
set -euo pipefail
cd "$(dirname "$0")/../../.."
here=bench/ui/activation
mkdir -p target/ui
dir=$(mktemp -d "$PWD/target/ui/activation.XXXXXXXX")
trap 'rm -r "$dir"' EXIT

stage() {
    mkdir "$dir/$1"
    cp -R "$here"/{aiv.toml,src} "$dir/$1/"
    bash packages/ui/install.sh "$dir/$1" >/dev/null
    mkdir "$dir/$1/host"
    cp packages/ui/web/{base.css,browser.mjs,project.mjs,pack.mjs} "$dir/$1/host/"
    ln -s "$PWD/packages/ui/web/node_modules" "$dir/$1/host/node_modules"
}

pack() {
    local at=$dir/$1
    "${AIVK:-$PWD/bin/javascript/aivk}" build "$at" --target javascript >/dev/null &&
        AIV_UI_AUDIT=1 node "$at/host/pack.mjs" "$at" "${2:-$here/profile.json}" "$at/index.html" --bare >/dev/null
}

# Another application in the same project, without the fixture's oracle.
replace() {
    cp "$here/$1/app.aivl" "$dir/$1/src/"
    sed 's/, "keyboard", "probes"\]/]/' "$here/aiv.toml" > "$dir/$1/aiv.toml"
    bash packages/ui/install.sh "$dir/$1" >/dev/null
}

browser() { pack "$1" && node "$here/observe.mjs" "$dir/$1" "${@:2}"; }

# The surface prints no state, so compare pixels. Started with 1, the fixture
# ignores what was pressed and draws the value that must follow each tap.
native() {
    local at=$dir/$1 kit=${AIVK:-$PWD/bin/native/aivk} bytes=1507920 count differ states x y value
    bash bench/ui/frame/build.sh "$at" "$at/fixture.elf" 2>/dev/null || return 1
    mkdir "$at/list"
    cp -R "$at/src" "$at/list/"
    cp "$here/native/taps.aivl" "$at/list/src/"
    sed 's/^entry = "app"/entry = "taps"/' "$at/aiv.toml" > "$at/list/aiv.toml"
    printf '\n[modules.taps]\nimports = ["app", "aiv/console"]\nexports = ["main"]\ngrants = ["Print"]\n' >> "$at/list/aiv.toml"
    "$kit" run "$at/list" > "$at/taps" || return 1
    count=$(wc -l < "$at/taps" | tr -d ' ')
    cut -d ' ' -f 1,2 "$at/taps" | bash bench/ui/frame/run.sh "$at/fixture.elf" > "$at/stream" || { echo "The program stopped with status $?"; return 1; }
    sed 's/.*/70 40/' "$at/taps" | bash bench/ui/frame/run.sh "$at/fixture.elf" 1 > "$at/reference" || return 1
    test "$(wc -c < "$at/stream")" -eq $((bytes*(count+1))) || return 1
    # Two values that look alike would hide a wrong press.
    mkdir "$at/frames"
    split -a 3 -b $bytes "$at/reference" "$at/frames/"
    states=$({ echo Ready; cut -d ' ' -f 3 "$at/taps"; } | sort -u | wc -l | tr -d ' ')
    test "$(cksum "$at/frames"/* | cut -d ' ' -f 1 | sort -u | wc -l)" -eq "$states" || return 1
    if ! differ=$(cmp "$at/stream" "$at/reference"); then
        differ=$(printf '%s' "$differ" | sed 's/.*[^0-9]\([0-9][0-9]*\), line.*/\1/')
        read -r x y value < <(sed -n "$(((differ-1)/bytes))p" "$at/taps")
        echo "Tap at $x,$y did not draw $value"
        return 1
    fi
    echo "$count taps on Linux ARM64 drew the $states expected states."
}

# Break one guard in a copy. The named check must be the one that fails.
reject() {
    local surface=$1 name=$2 file=$3 change=$4 expected=$5
    stage "$name"
    cp "$dir/$name/$file" "$dir/$name.before"
    sed "$change" "$dir/$name.before" > "$dir/$name/$file"
    if cmp -s "$dir/$name.before" "$dir/$name/$file"; then echo "$name did not apply" >&2; return 1; fi
    if "$surface" "$name" --fixture > "$dir/$name.log" 2>&1; then
        echo "Accepted $name" >&2
        return 1
    fi
    grep -qF "$expected" "$dir/$name.log" || { cat "$dir/$name.log" >&2; return 1; }
    echo "Rejected $name: $expected"
}

rules=src/layout.aivl
# The canvas is four covers without a token. These two keep it.
uncovered='s/case covers(item)/case item.rule.token == ""/'
panels='/^covers /,/^$/s/  _ -> item.rule.fill >= 0/  _ -> item.rule.token == ""/'
boxes='s/  units < 0 || size >= room -> room/  room >= 0 -> room/;s/missing(\[item.rect\],open) == \[\]/within(open,item.rect) != []/'
room='s/^  size < 5 || .* -> ""/  size < 5 -> ""/'
nothing='s/^  shown(raw,own,before,open) ->/  item.rect.w >= 0 ->/'
case "${1:-}" in
    "")
        stage original
        browser original
        jobs=()
        reject browser no-cover "$rules" "$uncovered" 'Keyboard step 9 focus=Covered value=Covered' & jobs+=($!)
        reject browser open-panel "$rules" "$panels" 'Keyboard step 10 focus=Masked value=Masked' & jobs+=($!)
        reject browser open-control "$rules" 's/  design.Control(_,_,_,_,_,_) -> True/  design.Control(_,_,_,_,_,_) -> False/' 'Keyboard step 10 focus=Under value=Under' & jobs+=($!)
        for job in "${jobs[@]}"; do wait "$job"; done
        jobs=()
        reject browser solid-glass "$rules" '/^covers /,/^$/s/item.rule.fill >= 0/item.rule.fill >= 0-1/' 'Keyboard step 16 focus=Half value=Half' & jobs+=($!)
        reject browser no-canvas "$rules" 's/let far = 1000000000/let far = 0/' 'Outside enabled after resize' & jobs+=($!)
        reject browser no-paint "$rules" "$nothing" 'Keyboard step 11 focus=Void value=Void' & jobs+=($!)
        reject browser text-box "$rules" "$boxes" 'Keyboard step 12 focus=Shy value=Shy' & jobs+=($!)
        reject browser no-room "$rules" "$room" 'Keyboard step 14 focus=Tall value=Tall' & jobs+=($!)
        reject browser tab-stop host/project.mjs 's/const enabled = open.length > 0/const enabled = control/' 'Keyboard step 1 focus=Flex' & jobs+=($!)
        reject browser whole-button host/project.mjs "s/if (parts) attrs/if (false) attrs/" 'Tap at 360,110' & jobs+=($!)
        for job in "${jobs[@]}"; do wait "$job"; done
        ;;
    --native)
        stage original
        native original
        jobs=()
        reject native no-cover "$rules" "$uncovered" 'Tap at 270,250 did not draw Flex' & jobs+=($!)
        reject native open-panel "$rules" "$panels" 'Tap at 270,250 did not draw Flex' & jobs+=($!)
        reject native no-paint "$rules" "$nothing" 'Tap at 270,295 did not draw Real' & jobs+=($!)
        reject native text-box "$rules" "$boxes" 'Tap at 50,190 did not draw Low' & jobs+=($!)
        reject native no-room "$rules" "$room" 'Tap at 140,190 did not draw Flat' & jobs+=($!)
        for job in "${jobs[@]}"; do wait "$job"; done
        ;;
    --pixels|--pixels-both)
        frames=${2:-60}
        stage pixels
        replace pixels
        sed "s/^base = 0/base = ${3:-0}/" "$here/pixels/app.aivl" > "$dir/pixels/src/app.aivl"
        sed 's/"receive"\]/"receive", "base", "tree", "alone", "solo", "without", "tile", "target", "seeds", "small"]/' "$dir/pixels/aiv.toml" > "$dir/manifest"
        mv "$dir/manifest" "$dir/pixels/aiv.toml"
        streams=()
        if [[ $1 == --pixels-both ]]; then
            cp -R "$dir/pixels" "$dir/mixed"
            sed 's/^style = "color"/style = "mixed"/' "$dir/pixels/src/app.aivl" > "$dir/mixed/src/app.aivl"
            for ((i=1; i<frames; i++)); do echo '200 880'; done > "$dir/next"
            for name in pixels mixed; do
                AIVK=$PWD/bin/native/aivk bash bench/ui/frame/build.sh "$dir/$name" "$dir/$name.elf" 2>/dev/null
                bash bench/ui/frame/run.sh "$dir/$name.elf" < "$dir/next" > "$dir/$name.0"
                bash bench/ui/frame/run.sh "$dir/$name.elf" 1 < "$dir/next" > "$dir/$name.1"
                streams+=("$dir/$name.0" "$dir/$name.1")
            done
        fi
        "${AIVK:-$PWD/bin/javascript/aivk}" build "$dir/pixels" --target javascript >/dev/null
        node "$here/pixels/observe.mjs" "$dir/pixels" "$frames" ${streams[@]+"${streams[@]}"}
        ;;
    --text)
        stage text
        replace text
        pages=33
        AIVK=$PWD/bin/native/aivk bash bench/ui/frame/build.sh "$dir/text" "$dir/text.elf" 2>/dev/null
        for ((i=1; i<pages; i++)); do echo '200 880'; done | bash bench/ui/frame/run.sh "$dir/text.elf" > "$dir/stream"
        pack text "$here/text/profile.json"
        node "$here/text/observe.mjs" "$dir/text" "$dir/stream" "$pages"
        ;;
    --focus)
        stage focus
        replace focus
        pack focus
        node "$here/focus/observe.mjs" "$dir/focus/index.html"
        ;;
    *) echo 'Usage: bash bench/ui/activation/check.sh [--native|--pixels [FRAMES] [FIRST]|--pixels-both [FRAMES] [FIRST]|--text|--focus]' >&2; exit 2 ;;
esac
