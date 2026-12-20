#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
dir=${1:?Expected an empty directory}
mkdir -p "$dir"
[[ -z $(ls -A "$dir") ]] || exit 2
cp -R examples/selector/{src,aiv.toml} "$dir/"
bash packages/ui/install.sh "$dir"
cp bench/ui/equivalence/journey.aivl "$dir/src/"
cat >> "$dir/aiv.toml" <<'TOML'

[modules.journey]
imports = ["state", "selector", "compose", "design", "layout", "ui"]
exports = ["press", "advance", "at", "view", "draw", "project"]
TOML
