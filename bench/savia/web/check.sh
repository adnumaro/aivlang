#!/bin/bash
# Static distribution checks only. Behavioral assertions live in the Aiv oracle.
set -euo pipefail
cd "$(dirname "$0")/../../.."
out=examples/savia/build
site=$out/site
shopt -s nullglob
scripts=("$site"/*.js)
styles=("$site"/*.css)
[[ ${#scripts[@]} == 1 && ${#styles[@]} == 1 ]]
[[ -f $out/js/aiv-runtime.mjs && ! -e $out/js/gleam.mjs ]]
for page in "$out/index.html" "$site/index.html"; do
    grep -q '<h1' "$page"
    grep -q 'role="checkbox"' "$page"
    if grep -Eq 'type="importmap"|data:text/javascript|template id="attribution"|unsafe-inline|gleam\.mjs' "$page"; then
        echo "Unexpected development metadata in $page" >&2
        exit 1
    fi
done
# Exact attribution stays available in each distribution, outside the UI.
grep -q 'The Gleam contributors' "$out/index.html"
grep -q 'The Gleam contributors' "$site/LICENSES.txt"
if grep -q 'The Gleam contributors' "$site/index.html"; then exit 1; fi
tail -c "$(wc -c < "$out/js/LICENCE" | tr -d ' ')" "$site/LICENSES.txt" | cmp - "$out/js/LICENCE"
grep -q 'LICENSES.txt' "${scripts[0]}"
# File names and integrity metadata must match the shipped bytes.
for file in "${scripts[0]}" "${styles[0]}"; do
    sha=$(shasum -a 256 "$file" | cut -c1-16)
    [[ ${file##*/} == "aiv.$sha.${file##*.}" ]]
    grep -Fq "${file##*/}" "$site/index.html"
    sum=$(openssl dgst -sha256 -binary "$file" | openssl base64 -A)
    grep -Fq "integrity=\"sha256-$sum\"" "$site/index.html"
done
# Exercise the packager's refusal to discard edits in a temporary build.
stage=$(mktemp -d "$PWD/target/savia-site.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/build"
cp -R "$out/js" "$stage/build/"
node runtime/surface/pack.mjs "$stage" >/dev/null
node runtime/surface/pack.mjs "$stage" >/dev/null
printf 'keep\n' > "$stage/build/site/edited.txt"
if node runtime/surface/pack.mjs "$stage" >"$stage/rebuild.log" 2>&1; then exit 1; fi
grep -q 'Preserve manual changes' "$stage/rebuild.log"
grep -qx keep "$stage/build/site/edited.txt"
echo 'Verified split assets, integrity, local license and safe site rebuilds.'
