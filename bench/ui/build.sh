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
        "${AIVK:-$PWD/bin/javascript/aivk}" build "$stage" --target javascript
        node packages/ui/web/pack.mjs "$stage" examples/prisma/web.json "$stage/index.html"
        node packages/ui/web/pack.mjs "$stage" examples/prisma/web.json "$stage/portable.html" --bare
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
        # Compare actual input through the ELF with center taps on the same buttons.
        # Both start in Espacio, miss just outside Mix, then mix and switch to Papel.
        printf '17 847\n19 848\n217 23\n' | bash bench/ui/frame/run.sh "$out/prisma.elf" 1 > "$stage/corners"
        printf '17 847\n206 872\n259 40\n' | bash bench/ui/frame/run.sh "$out/prisma.elf" 1 > "$stage/centers"
        cmp "$stage/corners" "$stage/centers"
        test "$(wc -c < "$stage/corners")" -eq 6031680
        dd if="$stage/corners" bs=1507920 skip=1 count=1 2>/dev/null | cmp - "$stage/alt"
        for i in 2 3; do
            dd if="$stage/corners" of="$stage/next" bs=1507920 skip="$i" count=1 2>/dev/null
            status=0
            cmp -s "$stage/alt" "$stage/next" || status=$?
            test "$status" -eq 1
            mv "$stage/next" "$stage/alt"
        done
        echo 'ARM64 corner and center taps matched. Only the outside tap left the frame unchanged.'
        mv "$stage/stream" "$out/prisma.bgra"
        ;;
    *) echo "Usage: bash bench/ui/build.sh --web|--native" >&2; exit 2 ;;
esac
