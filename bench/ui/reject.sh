#!/bin/bash
# Break an isolated copy of the client. No partially drawn screen.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p target
stage=$(mktemp -d "$PWD/target/rejected-ui.XXXXXXXX")
trap 'rm -r "$stage"' EXIT
refuse() {
    local dir=$stage/$2
    bash bench/ui/stage.sh "$dir" >/dev/null
    sed "$3" examples/prisma/src/screen.aivl > "$dir/src/screen.aivl"
    if cmp -s examples/prisma/src/screen.aivl "$dir/src/screen.aivl"; then echo "$2 did not apply" >&2; exit 1; fi
    case "$1" in
        --web)
            "${AIVK:-$PWD/bin/javascript/aivk}" build "$dir" --target javascript
            if node packages/ui/web/pack.mjs "$dir" examples/prisma/web.json "$dir/out.html" --bare 2>"$dir/error"; then
                echo "Unexpectedly packaged a client with $2." >&2
                exit 1
            fi
            grep -qF 'Aiv UI rejected the tree or styles' "$dir/error"
            test ! -f "$dir/out.html"
            ;;
        --native)
            bash bench/ui/frame/build.sh "$dir" "$dir/out.elf"
            status=0
            bash bench/ui/frame/run.sh "$dir/out.elf" </dev/null > "$dir/stream" || status=$?
            test "$status" -eq 3
            test ! -s "$dir/stream"
            ;;
        *) exit 2 ;;
    esac
    echo "Rejected $2 before output."
}
refuse "${1:-}" missing-style 's/compose.group("page",/compose.group("unbound",/'
# The unselected mode has no fill. Without its text nobody can see the button.
refuse "${1:-}" invisible-button 's/compose.text(variant(m.night) <> ".text","Espacio")/compose.text(variant(m.night) <> ".text"," ")/'
