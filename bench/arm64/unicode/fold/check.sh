#!/bin/bash
# Compare the pinned Unicode simple mappings with both execution targets.
set -euo pipefail
cd "$(dirname "$0")/../../../.."
source bench/arm64/strings/common.sh
dir=$(mktemp -d "$PWD/target/fold-check.XXXXXX")
trap 'rm -r "$dir"' EXIT
cache=${UCD_FOLD_CACHE:-"$PWD/target/ucd16"}
mkdir -p "$cache" "$dir/src"
# Fetch only when the caller sets AIV_FETCH=1. An offline run without the files skips the check.
source_file() {
    local version=$1 file="$cache/$2" digest=$3
    local url="https://www.unicode.org/Public/$version/ucd/CaseFolding.txt"
    if [[ ! -f $file ]]; then
        if [[ ${AIV_OFFLINE:-0} == 1 ]]; then echo "Skipped the fold check. Missing $file"; exit 0; fi
        if [[ ${AIV_FETCH:-0} != 1 ]]; then echo "Missing $file. Set AIV_FETCH=1 to fetch $url" >&2; exit 1; fi
        curl -fsSL --retry 3 --connect-timeout 15 --proto '=https' --proto-redir '=https' "$url" -o "$dir/data"
        printf '%s  %s\n' "$digest" "$dir/data" | shasum -a 256 -c - >/dev/null
        mv "$dir/data" "$file"
    fi
    printf '%s  %s\n' "$digest" "$file" | shasum -a 256 -c -
}
source_file 16.0.0 CaseFolding.txt 6f1f9c588eb4a5c718d9e8f93b782685e5c7fec872cf05e8e6878053599e09bb
source_file 17.0.0 CaseFolding-17.txt ff8d8fefbf123574205085d6714c36149eb946d717a0c585c27f0f4ef58c4183
rustc --edition 2021 bench/arm64/unicode/fold/data.rs -o "$dir/pack"
"$dir/pack" "$cache/CaseFolding.txt" "$cache/CaseFolding-17.txt" "$dir"
cmp runtime/native/casefold.aivl "$dir/casefold.aivl"
cp "$dir/pairs.aivl" bench/arm64/unicode/fold/check.aivl "$dir/src/"
echo 'entry = "check"' > "$dir/aiv.toml"
bin/aivk form modules/check --project "$dir" exports=main imports=aiv/console,aiv/json,pairs calls=any grants=Print
bin/aivk form modules/pairs --project "$dir" exports=left,right,later_left,later_right
"$kit" build "$dir"
escript "$dir/build/check.escript" > "$dir/otp"
"$kit" build "$dir" "${flags[@]}"
run_arm "$dir/build/check.elf" > "$dir/arm"
cmp "$dir/otp" "$dir/arm"
grep -Fx '1484 simple folds, 28 excluded pairs, brackets and controls passed' "$dir/otp"
