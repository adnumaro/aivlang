#!/bin/bash
# Verify embedded NFC tables and run the actual Aiv implementation on Linux ARM64.
set -euo pipefail
cd "$(dirname "$0")/../../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
cache=${UCD_CACHE:-"$PWD/target/ucd17"}
mkdir -p target "$cache"
stage=$(mktemp -d "$PWD/target/aiv-nfc.XXXXXX")
trap 'rm -r "$stage"' EXIT

source_file() {
    local version=$1 name=$2 digest=$3 target="$cache/${4:-$2}"
    if [[ ! -f "$target" ]]; then
        if [[ ${AIV_OFFLINE:-0} == 1 ]]; then echo "Missing cached $target" >&2; exit 1; fi
        local url="https://www.unicode.org/Public/$version/ucd/$name"
        if [[ ${AIV_FETCH:-0} != 1 ]]; then echo "Missing $target. Set AIV_FETCH=1 to fetch $url" >&2; exit 1; fi
        curl -fsSL --retry 3 --connect-timeout 15 --proto '=https' --proto-redir '=https' "$url" -o "$stage/download"
        printf '%s  %s\n' "$digest" "$stage/download" | shasum -a 256 -c - >/dev/null
        mv "$stage/download" "$target"
    fi
    printf '%s  %s\n' "$digest" "$target" | shasum -a 256 -c -
}
source_file 17.0.0 UnicodeData.txt 2e1efc1dcb59c575eedf5ccae60f95229f706ee6d031835247d843c11d96470c
source_file 17.0.0 DerivedNormalizationProps.txt 71fd6a206a2c0cdd41feb6b7f656aa31091db45e9cedc926985d718397f9e488
source_file 17.0.0 NormalizationTest.txt 5019ffd530751a741900c849c0e010332f142a3612234639bd200b82138a87db
source_file 9.0.0 NormalizationTest.txt 2d48d848656b3cf889df59980ab13551988950c4ca8c5190a17c691a17f8b9bb old.txt

mkdir "$stage/src"
rustc --edition 2021 bench/qwen/nfc/data.rs -o "$stage/pack"
"$stage/pack" "$cache" "$stage"
cmp "$stage/nfc_data.aivl" examples/qwen/src/nfc_data.aivl
cp -R bench/qwen/nfc/{aiv.toml,contracts} "$stage/"
cp examples/qwen/src/{weights,nfc,nfc_data}.aivl bench/qwen/nfc/conformance.aivl "$stage/spec.aivl" "$stage/src/"
PATH="" "$kit" build "$stage" --target aarch64-linux --freestanding
pull=missing
if [[ ${AIV_OFFLINE:-0} == 1 ]]; then pull=never; fi
docker run --rm --pull="$pull" --platform linux/arm64 --cpus=1 --network none --read-only \
    --user 10002:10002 --cap-drop ALL --security-opt no-new-privileges \
    --mount "type=bind,src=$stage/build/conformance.elf,dst=/entry,readonly" \
    --mount "type=bind,src=$stage/vectors,dst=/vectors,readonly" \
    --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
echo 'NFC assertions and both 16 KiB stress cases passed on Linux ARM64.'
