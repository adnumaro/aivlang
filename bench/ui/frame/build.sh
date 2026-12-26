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
cp -R "$project/src" "$project/contracts" "$stage/"
for module in surface paint font; do
    if [[ -e "$stage/src/$module.aivl" || -L "$stage/src/$module.aivl" ]]; then
        echo "Native module name already in use: $module" >&2
        exit 1
    fi
done
sed 's/^[[:space:]]*entry[[:space:]]*=.*/entry = "surface"/' "$project/aiv.toml" > "$stage/aiv.toml"
"$kit" form modules/surface --project "$stage" exports=main imports=app,domain,design,layout,aiv/machine,paint,font calls=any grants=Machine
"$kit" form modules/paint --project "$stage" exports=box,pill imports=aiv/machine grants=Machine
"$kit" form modules/font --project "$stage" exports=label,width imports=paint,aiv/machine calls=any grants=Machine
cp "$root/bench/ui/frame/surface.aivl" "$root/bench/savia/frame/"{paint,font}.aivl "$stage/src/"
"$kit" build "$stage" --target aarch64-linux --freestanding >/dev/null
mv "$stage/build/surface.elf" "$output"
echo "Built $output" >&2
