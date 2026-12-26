#!/bin/sh
# How long html.render takes for a table of many rows and for a deep page. The rows have
# five elements, a class, an address and one string to escape. AIVK selects a Kit.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
aivk=${AIVK:-$here/../../bin/aivk}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/src" "$work/static"
echo ".row { margin: 0 }" > "$work/static/site.css"
echo 'entry = "main"' > "$work/aiv.toml"
cp "$here/time.aivl" "$work/src/main.aivl"
"$aivk" form modules/main --project "$work" exports=main,rows,deep imports=aiv/html,aiv/console grants=Print > "$work/log"
"$aivk" build "$work" > "$work/log"
escript "$here/time.escript" "$work/build/main.escript"
