#!/bin/bash
# Inject a missing root style into an isolated copy. No partially drawn screen.
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p target
stage=$(mktemp -d "$PWD/target/rejected-ui.XXXXXXXX")
trap 'rm -r "$stage"' EXIT
bash bench/ui/stage.sh "$stage"
sed 's/compose.group("page",/compose.group("unbound",/' examples/prisma/src/screen.aivl > "$stage/src/screen.aivl"
grep -qF 'compose.group("unbound",' "$stage/src/screen.aivl"
case "${1:-}" in
    --web)
        "${AIVK:-$PWD/bin/javascript/aivk}" build "$stage" --target javascript
        if node packages/ui/web/pack.mjs "$stage" examples/prisma/web.json "$stage/out.html" --bare 2>"$stage/error"; then
            echo 'Unexpectedly packaged a missing style.' >&2
            exit 1
        fi
        grep -qF 'Aiv UI rejected the tree or styles' "$stage/error"
        test ! -f "$stage/out.html"
        ;;
    --native)
        bash bench/ui/frame/build.sh "$stage" "$stage/out.elf"
        status=0
        bash bench/ui/frame/run.sh "$stage/out.elf" </dev/null > "$stage/stream" || status=$?
        test "$status" -eq 3
        test ! -s "$stage/stream"
        ;;
    *) exit 2 ;;
esac
echo 'Rejected a missing style before output.'
