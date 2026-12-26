#!/bin/sh
# Run after just console-kit with cached Rust dependencies. No OTP or Node needed.
set -eu
umask 077
cd "$(dirname "$0")/.."
work=$(cd "${TMPDIR:-/tmp}" && mktemp -d "$PWD/aiv-client.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
project="$work/pure client"
dest="$work/javascript kit"
mkdir -p "$project/src/shared" "$work/empty"
printf '%s\n' 'entry = "app"' >"$project/aiv.toml"
printf '%s\n' 'Model(title String)' >"$project/src/shared/domain.aivl"
printf '%s\n' 'main = Model("Ready")' >"$project/src/app.aivl"
bin/console/aivk form modules/shared/domain exports=none --project "$project" >/dev/null
bin/console/aivk form modules/app exports=main imports=shared/domain --project "$project" >/dev/null

# A project with a local dependency still defaults to the console Kit.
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
test -f "$project/build/js/app.mjs"
test -f "$project/build/js/shared/domain.mjs"
test -f "$project/build/js/aiv-runtime.mjs"
test -f "$project/build/js/LICENCE"
echo 'The same client selected console by default and JavaScript on request.'
