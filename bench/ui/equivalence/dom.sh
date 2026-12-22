#!/bin/bash
# Build the real browser host twice. Seed a positional key only in the second copy.
set -euo pipefail
dir=${1:?Expected a staged selector}
here=bench/ui/equivalence/dom
host="$dir/host"
out="$PWD/target/ui/equivalence"
mkdir -p "$host" "$out"
cp "$here"/{frame,app}.aivl "$dir/src/"
cat >> "$dir/aiv.toml" <<'TOML'

[modules.frame]
imports = ["state"]
exports = []

[modules.app]
imports = ["state", "journey", "frame"]
exports = ["start", "view", "draw", "focus", "request", "receive", "reference", "items", "verdict"]
TOML
"${AIVK:-$PWD/bin/javascript/aivk}" build "$dir" --target javascript
cp packages/ui/web/{base.css,pack.mjs,browser.mjs,project.mjs} "$here/observe.mjs" "$host/"
ln -s "$PWD/packages/ui/web/node_modules" "$host/node_modules"
pack() {
    AIV_UI_AUDIT=1 node "$host/pack.mjs" "$dir" "$here/profile.json" "$out/$1.html" "$host/observe.mjs"
}
pack index
sed 's/JSON.stringify(\[kind.name,kind.key\])/String(rows.length)/' packages/ui/web/project.mjs > "$host/project.mjs"
if cmp -s packages/ui/web/project.mjs "$host/project.mjs"; then echo 'Identity mutation did not apply' >&2; exit 1; fi
pack positional
echo 'Open both standalone pages. Expected index: dom-equivalence-ok. Expected positional: dom-identity-failed.'
