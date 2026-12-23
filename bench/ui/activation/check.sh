#!/bin/bash
# Opt-in input replay. Keep the fixture out of the shipped pages.
# The browser by default, Linux ARM64 or local Docker with --native.
# --scenes and --scenes-native replay the scenes of three reviews.
# --pixels [FRAMES] [FIRST] asks the pixels of random views, eight in a frame.
# --pixels-both does it in Chromium and on ARM64, with both Kits and up to 64 frames.
# --edges [POINTS] [SCENES] [FIRST] asks painted pixels at 28 widths and scales,
# and wrong builds of the browser host. --edges-both asks the ARM64 program too.
# --text compares the ink of many texts on both surfaces. It needs both Kits.
# --focus only observes the focus ring of a control that shows a sliver.
set -euo pipefail
cd "$(dirname "$0")/../../.."
here=bench/ui/activation
mkdir -p target/ui
dir=$(mktemp -d "$PWD/target/ui/activation.XXXXXXXX")
trap 'rm -r "$dir"' EXIT
# Another application of the same project, in its own directory.
fixture=

stage() {
    mkdir "$dir/$1"
    cp -R "$here"/{aiv.toml,src} "$dir/$1/"
    if [[ -n "$fixture" ]]; then cp "$here/$fixture"/*.aivl "$dir/$1/src/"; fi
    if [[ $fixture == edges ]]; then
        sed "s/^base = 0/base = $first/" "$here/edges/app.aivl" > "$dir/$1/src/app.aivl"
        sed 's/"receive", "keyboard", "probes"\]/"receive", "facts"]/' "$here/aiv.toml" > "$dir/$1/aiv.toml"
    fi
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

browser() { pack "$1" && node "$here/$fixture/observe.mjs" "$dir/$1" "${@:2}"; }

asked() { pack "$1" "$here/edges/profile.json" && node "$here/edges/observe.mjs" "$dir/$1" "${@:2}"; }
wrong() { AIV_FIRST=1 asked "$1" 1000 12; }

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
    test "$(cksum "$at/frames"/* | cut -d ' ' -f 1 | sort -u | wc -l)" -ge "$states" || return 1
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
host=host/browser.mjs
first=${4:-0}
drawn='s/case piece.item.rule.fill >= 0 || glass/case glass/'
share='s/^  let open = missing(top,areas(shared))$/  let open = top/'
canvas='s/lift(within(\[piece.item.rect\],canvas),/lift([piece.item.rect],/'
mute='s/^  mute \&\& piece.item/  piece.own > 99 \&\& piece.item/'
covered='/^  topped(item.rect,rest) -> "covered"$/d'
room='s/^  size < 5 || .* -> ""/  size < 5 -> ""/'
contrast='s/>= 303\*smaller(x,y)/>= smaller(x,y)/'
paper='s/^paper = 16777215$/paper = 0/'
case "${1:-}" in
    "")
        stage original
        browser original
        jobs=()
        reject browser no-cover "$rules" "$drawn" 'Keyboard step 10 focus=Masked value=Masked' & jobs+=($!)
        reject browser no-share "$rules" "$share" 'Keyboard step 10 focus=Bare value=Bare' & jobs+=($!)
        reject browser no-canvas "$rules" "$canvas" 'Keyboard step 1 focus=Flex' & jobs+=($!)
        reject browser drawn-label "$rules" "$mute" 'Keyboard step 11 focus=Flat value=Flat' & jobs+=($!)
        for job in "${jobs[@]}"; do wait "$job"; done
        jobs=()
        reject browser covered-label "$rules" "$covered" 'Keyboard step 11 focus=Far value=Far' & jobs+=($!)
        reject browser no-room "$rules" "$room" 'Keyboard step 13 focus=Slim value=Slim' & jobs+=($!)
        reject browser tab-stop host/project.mjs 's/const enabled = open.length > 0/const enabled = control/' 'Keyboard step 1 focus=Flex' & jobs+=($!)
        reject browser whole-button host/project.mjs "s/if (parts) attrs/if (false) attrs/" 'Tap at 360,110' & jobs+=($!)
        for job in "${jobs[@]}"; do wait "$job"; done
        ;;
    --native)
        stage original
        native original
        jobs=()
        reject native no-cover "$rules" "$drawn" 'Tap at 270,250 did not draw Flex' & jobs+=($!)
        reject native no-share "$rules" "$share" 'Tap at 270,40 did not draw Flex' & jobs+=($!)
        reject native drawn-label "$rules" "$mute" 'Tap at 50,190 did not draw Low' & jobs+=($!)
        reject native no-room "$rules" "$room" 'Tap at 140,190 did not draw Flat' & jobs+=($!)
        for job in "${jobs[@]}"; do wait "$job"; done
        ;;
    --scenes)
        fixture=scenes
        stage original
        browser original
        jobs=()
        reject browser no-contrast "$rules" "$contrast" 'after 15 scenes' & jobs+=($!)
        reject browser black-paper "$rules" "$paper" 'after 13 scenes' & jobs+=($!)
        for job in "${jobs[@]}"; do wait "$job"; done
        ;;
    --scenes-native)
        fixture=scenes
        stage original
        native original
        ;;
    --pixels|--pixels-both)
        frames=${2:-60}
        stage pixels
        replace pixels
        sed "s/^base = 0/base = ${3:-0}/" "$here/pixels/app.aivl" > "$dir/pixels/src/app.aivl"
        sed 's/"receive"\]/"receive", "base", "tree", "sheet", "tile", "blame", "target", "seeds", "small"]/' "$dir/pixels/aiv.toml" > "$dir/manifest"
        mv "$dir/manifest" "$dir/pixels/aiv.toml"
        streams=()
        if [[ $1 == --pixels-both ]]; then
            for ((i=1; i<frames; i++)); do echo '200 880'; done > "$dir/next"
            AIVK=$PWD/bin/native/aivk bash bench/ui/frame/build.sh "$dir/pixels" "$dir/pixels.elf" 2>/dev/null
            bash bench/ui/frame/run.sh "$dir/pixels.elf" < "$dir/next" > "$dir/red"
            bash bench/ui/frame/run.sh "$dir/pixels.elf" 1 < "$dir/next" > "$dir/flat"
            streams=("$dir/red" "$dir/flat")
        fi
        "${AIVK:-$PWD/bin/javascript/aivk}" build "$dir/pixels" --target javascript >/dev/null
        node "$here/pixels/observe.mjs" "$dir/pixels" "$frames" ${streams[@]+"${streams[@]}"}
        ;;
    --edges|--edges-both)
        fixture=edges
        points=${2:-150} scenes=${3:-6}
        elf=
        stage original
        if [[ $1 == --edges-both ]]; then
            elf=$dir/edges.elf
            AIVK=$PWD/bin/native/aivk bash bench/ui/frame/build.sh "$dir/original" "$elf" 2>/dev/null
        fi
        asked original "$points" "$scenes" $elf
        if [[ $1 == --edges-both ]]; then exit; fi
        jobs=()
        reject wrong browser-alone "$host" 's/(key || agrees(press))/true/' 'shows' & jobs+=($!)
        reject wrong click-point "$host" "s/if (e.isPrimary) point = e },true)/},true);window.addEventListener('click', e => { point = e },true)/" 'and activates' & jobs+=($!)
        reject wrong exact-point "$host" 's/^    return \[from,Math.ceil.*/    return [Math.floor((at-start)\/scale),1]/' 'shows' & jobs+=($!)
        reject wrong finger "$host" 's/const button = near .*/const button = near/; s/agrees(press))/true)/' 'finger' & jobs+=($!)
        for job in "${jobs[@]}"; do wait "$job"; done
        jobs=()
        reject wrong device-only "$host" 's/,first+.5-half)/)/; s/,last+.5+half)/)/' 'shows' & jobs+=($!)
        reject wrong css-only "$host" 's/(device+.5-half)\/ratio,//; s/(device+.5+half)\/ratio,//' 'shows' & jobs+=($!)
        reject wrong thin-box "$host" 's/const half = root.*/const half = .25/' 'activates L' & jobs+=($!)
        reject wrong no-strip "$rules" 's/^thin all:List(design.Item) reach:Int = .*/thin all:List(design.Item) reach:Int = narrow(all,[],0)/' 'beside' & jobs+=($!)
        for job in "${jobs[@]}"; do wait "$job"; done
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
    *) echo 'Usage: bash bench/ui/activation/check.sh [--native|--scenes|--scenes-native|--pixels [FRAMES] [FIRST]|--pixels-both [FRAMES] [FIRST]|--edges [POINTS] [SCENES] [FIRST]|--edges-both [POINTS] [SCENES] [FIRST]|--text|--focus]' >&2; exit 2 ;;
esac
