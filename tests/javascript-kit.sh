#!/bin/sh
# Run after just console-kit with cached Rust dependencies. No OTP or Node needed.
set -eu
umask 077
cd "$(dirname "$0")/.."
work=$(cd "${TMPDIR:-/tmp}" && mktemp -d "$PWD/aiv-client.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
project="$work/browser client"
dest="$work/javascript kit"
mkdir "$project" "$work/empty"
cp -R examples/selector/aiv.toml examples/selector/contracts examples/selector/src "$project/"
bash packages/ui/install.sh "$project" --components
test ! -e "$project/src/layout.aivl"

# Installing UI does not opt the application into a different compiler.
CARGO=false sh packaging/kit.sh "$project" "$work/default"
cmp bin/console/aivk "$work/default/bin/aivk"
if CARGO=false sh packaging/kit.sh examples/tasks "$dest" javascript >"$work/out" 2>"$work/issue"; then
    echo 'A service was accepted as a JavaScript client.' >&2
    exit 1
fi
grep -q '"code":"J001"' "$work/issue"
test ! -e "$dest"
test ! -s "$work/out"

sh packaging/kit.sh "$project" "$dest" javascript
cmp compiler/LICENCE "$dest/notices/core/LICENCE"
test ! -e "$dest/notices/native"
test -z "$(find "$dest/bin" ! -path "$dest/bin" ! -path "$dest/bin/aivk" -print)"
test ! -e "$project/build"
PATH="$work/empty" "$dest/bin/aivk" build "$project" --target javascript
test -f "$project/build/js/selector.mjs"
test -f "$project/build/js/ui.mjs"
test ! -e "$project/build/js/layout.mjs"
test -f "$project/build/js/LICENCE"
echo 'The same client selected console by default and JavaScript on request.'
