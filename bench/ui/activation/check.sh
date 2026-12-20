#!/bin/bash
# Opt-in browser and keyboard replay. Keep the fixture out of the shipped pages.
set -euo pipefail
cd "$(dirname "$0")/../../.."
here=bench/ui/activation
dir=$(mktemp -d "$PWD/target/ui/activation.XXXXXXXX")
trap 'rm -r "$dir"' EXIT
cp -R "$here"/{aiv.toml,src} "$dir/"
bash packages/ui/install.sh "$dir"
"${AIVK:-$PWD/bin/javascript/aivk}" build "$dir" --target javascript
AIV_UI_AUDIT=1 node packages/ui/web/pack.mjs "$dir" "$here/profile.json" "$dir/index.html" --bare
node "$here/observe.mjs" "$dir"
