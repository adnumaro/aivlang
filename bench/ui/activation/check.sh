#!/bin/bash
# Opt-in input replay. Keep the fixture out of the shipped pages.
# The browser by default, Linux ARM64 or local Docker with --native.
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

browser() {
    local at=$dir/$1
    shift
    "${AIVK:-$PWD/bin/javascript/aivk}" build "$at" --target javascript >/dev/null &&
        AIV_UI_AUDIT=1 node "$at/host/pack.mjs" "$at" "$here/profile.json" "$at/index.html" --bare >/dev/null &&
        node "$here/observe.mjs" "$at" "$@"
}

# The surface prints no state. The status text makes the frames of two values
# differ, so every value must own exactly one frame.
native() {
    local at=$dir/$1 kit=${AIVK:-$PWD/bin/native/aivk} bytes=1507920 count
    bash bench/ui/frame/build.sh "$at" "$at/fixture.elf" 2>/dev/null || return 1
    cp -R "$at/src" "$at/aiv.toml" "$dir/taps/"
    cp "$here/native/taps.aivl" "$dir/taps/src/"
    sed 's/^entry = "app"/entry = "taps"/' "$at/aiv.toml" > "$dir/taps/aiv.toml"
    printf '\n[modules.taps]\nimports = ["app", "aiv/console"]\nexports = ["main"]\ngrants = ["Print"]\n' >> "$dir/taps/aiv.toml"
    "$kit" run "$dir/taps" > "$at/taps" || return 1
    count=$(wc -l < "$at/taps" | tr -d ' ')
    test "$count" -gt 0 || return 1
    cut -d ' ' -f 1,2 "$at/taps" | bash bench/ui/frame/run.sh "$at/fixture.elf" > "$at/stream" || return 1
    test "$(wc -c < "$at/stream")" -eq $((bytes*(count+1))) || return 1
    local i=0 x y value
    mkdir "$at/frames"
    while read -r x y value; do
        i=$((i+1))
        dd if="$at/stream" of="$at/frame" bs=$bytes skip=$i count=1 2>/dev/null
        if [[ ! -f "$at/frames/$value" ]]; then
            for other in "$at/frames"/*; do
                if [[ -f "$other" ]] && cmp -s "$at/frame" "$other"; then
                    echo "Tap at $x,$y drew ${other##*/} instead of $value"
                    return 1
                fi
            done
            mv "$at/frame" "$at/frames/$value"
        elif ! cmp -s "$at/frame" "$at/frames/$value"; then
            echo "Tap at $x,$y did not draw $value"
            return 1
        fi
    done < "$at/taps"
    echo "$count taps on Linux ARM64 drew the $(ls "$at/frames" | wc -l | tr -d ' ') expected states."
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
uncovered='s/pressed,seen(\[rect\],tail))/pressed,[rect])/'
panels='s/  _ -> item.rule.fill >= 0/  _ -> False/'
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
        reject browser solid-glass "$rules" 's/item.rule.fill >= 0/item.rule.fill >= 0-1/' 'Keyboard step 11 focus=Half value=Half' & jobs+=($!)
        reject browser no-canvas "$rules" 's/keep(overlap(part,canvas),/keep(part,/' 'Outside enabled after resize' & jobs+=($!)
        reject browser tab-stop host/project.mjs 's/const enabled = open.length > 0/const enabled = control/' 'Keyboard step 1 focus=Flex' & jobs+=($!)
        reject browser whole-button host/project.mjs "s/if (parts) attrs/if (false) attrs/" 'Tap at 360,110' & jobs+=($!)
        for job in "${jobs[@]}"; do wait "$job"; done
        ;;
    --native)
        mkdir "$dir/taps"
        stage original
        native original
        reject native no-cover "$rules" "$uncovered" 'Tap at 270,250 did not draw Flex'
        reject native open-panel "$rules" "$panels" 'Tap at 270,250 did not draw Flex'
        ;;
    *) echo 'Usage: bash bench/ui/activation/check.sh [--native]' >&2; exit 2 ;;
esac
