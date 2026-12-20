#!/bin/bash
# Keep the client template unchanged and stage only the modules it requests.
set -euo pipefail
cd "$(dirname "$0")/../.."
out="$PWD/target/ui"
mkdir -p "$out"
stage=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -r "$stage"' EXIT
bash bench/ui/stage.sh "$stage"
case "${1:-}" in
    --web)
        "${AIVK:-$PWD/bin/aivk}" build "$stage" --target javascript
        node runtime/ui/web/pack.mjs "$stage" examples/prisma/web.json "$stage/index.html"
        node runtime/ui/web/pack.mjs "$stage" examples/prisma/web.json "$stage/portable.html" --bare
        mv "$stage/index.html" "$stage/portable.html" "$out/"
        ;;
    --native)
        bash bench/ui/frame/build.sh "$stage" "$out/prisma.elf"
        bash bench/ui/frame/check.sh "$stage"
        printf '327 40\n204 632\n250 730\n182 875\n' |
            bash bench/ui/frame/run.sh "$out/prisma.elf" > "$stage/stream"
        test "$(wc -c < "$stage/stream")" -eq 7539600
        bash bench/ui/frame/run.sh "$out/prisma.elf" 1 </dev/null > "$stage/alt"
        dd if="$stage/stream" bs=1507920 skip=1 count=1 2>/dev/null | cmp - "$stage/alt"
        mv "$stage/stream" "$out/prisma.bgra"
        ;;
    *) echo "Usage: bash bench/ui/build.sh --web|--native" >&2; exit 2 ;;
esac
