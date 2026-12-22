#!/bin/bash
set -euo pipefail
if [[ $# != 2 || ! -f "$1/aiv.toml" || ! -d "$1/src" || -L "$1/src" || -d "$2" ]]; then
    echo 'Usage: bash bench/ui/frame/build.sh STAGED_PROJECT OUTPUT.elf' >&2
    exit 2
fi
project=$1
output=$2
root=$(cd "$(dirname "$0")/../../.." && pwd -P)
kit=${AIVK:-"$root/bin/native/aivk"}
dir=$(dirname "$output")
mkdir -p "$dir"
stage=$(mktemp -d "$dir/.frame.XXXXXXXX")
trap 'rm -r "$stage"' EXIT

# Keep the client and its installed modules unchanged.
cp -R "$project/src" "$stage/"
for module in surface paint font; do
    if [[ -e "$stage/src/$module.aivl" || -L "$stage/src/$module.aivl" ]]; then
        echo "Native module name already in use: $module" >&2
        exit 1
    fi
done
sed 's/^[[:space:]]*entry[[:space:]]*=.*/entry = "surface"/' "$project/aiv.toml" > "$stage/aiv.toml"
cat >> "$stage/aiv.toml" <<'TOML'

[modules.surface]
imports = ["app", "domain", "design", "layout", "aiv/machine", "paint", "font"]
grants = ["Machine"]
exports = ["main"]

[modules.paint]
imports = ["aiv/machine"]
grants = ["Machine"]
exports = ["box", "pill"]

[modules.font]
imports = ["paint", "aiv/machine"]
grants = ["Machine"]
exports = ["label", "width"]
TOML
cp "$root/bench/ui/frame/surface.aivl" "$root/bench/savia/frame/"{paint,font}.aivl "$stage/src/"
"$kit" build "$stage" --target aarch64-linux --freestanding >/dev/null
mv "$stage/build/surface.elf" "$output"
echo "Built $output" >&2
