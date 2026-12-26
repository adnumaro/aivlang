#!/bin/bash
# Artifact and build diagnostics only. Prisma behavior lives in prisma/checks.aivl.
set -euo pipefail
cd "$(dirname "$0")/../.."
out="$PWD/target/ui"
full="$out/index.html"
bare="$out/portable.html"
for page in "$full" "$bare"; do
    grep -qF '<button ' "$page"
    grep -qF 'The Gleam contributors' "$page"
    grep -qF "script-src 'sha256-" "$page"
    if grep -qE '<script[^>]* src=|<link[^>]* href=|<template id="attribution"' "$page"; then
        echo 'Unexpected external dependency or license element.' >&2
        exit 1
    fi
done
for marker in 'WebGLRenderer' 'Three.js Authors' 'Bootstrap Authors' 'Tailwind Labs' 'tracking-'; do
    grep -iqF "$marker" "$full"
    if grep -iqF "$marker" "$bare"; then
        echo "Unexpected dependency in portable HTML: $marker" >&2
        exit 1
    fi
done
stage=$(mktemp -d "$out/profile.XXXXXXXX")
trap 'rm -r "$stage"' EXIT
bash bench/ui/stage.sh "$stage"
"${AIVK:-$PWD/bin/javascript/aivk}" build "$stage" --target javascript
for name in Tailwind Bootstrap; do
    case "$name" in
        Tailwind) class=tabular-nums ;;
        Bootstrap) class=user-select-none ;;
    esac
    sed "s/$class/unknown-utility/" examples/prisma/web.json > "$stage/bad.json"
    if node packages/ui/web/pack.mjs "$stage" "$stage/bad.json" "$stage/invalid.html" 2>"$stage/error"; then
        echo "Accepted an unsupported $name utility" >&2
        exit 1
    fi
    grep -qF "Unknown $name utility unknown-utility" "$stage/error"
    test ! -f "$stage/invalid.html"
done
echo 'Verified both standalone profiles, notices and utility diagnostics.'
