#!/usr/bin/env bash
# Full, opt-in, CPU-only differential test. Nothing here is linked into Aiv.
set -euo pipefail
cd "$(dirname "$0")/../../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
suite="$PWD/bench/qwen/parity"
cache=${QWEN_CACHE:-"$PWD/target/qwen-cache"}
examples/qwen/fetch.sh "$cache"
cache=$(cd "$cache" && pwd)
revision=7ae557604adf67be50417f59c2c2f167def9a775
base="https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct/resolve/$revision"
config() {
    local path="$cache/$1" sha=$2
    if [[ ! -f $path && ${AIV_OFFLINE:-0} != 1 ]]; then
        if [[ ${AIV_FETCH:-0} != 1 ]]; then echo "Missing $path. Set AIV_FETCH=1 to fetch $base/$1" >&2; exit 1; fi
        local tmp
        tmp=$(mktemp "$cache/.config.XXXXXX")
        curl -fsSL --retry 3 --proto '=https' --proto-redir '=https' "$base/$1" -o "$tmp"
        printf '%s  %s\n' "$sha" "$tmp" | shasum -a 256 -c -
        mv "$tmp" "$path"
    fi
    printf '%s  %s\n' "$sha" "$path" | shasum -a 256 -c -
}
config config.json 18e18afcaccafade98daf13a54092927904649e1dd4eba8299ab717d5d94ff45
config tokenizer_config.json 5b5d4f65d0acd3b2d56a35b56d374a36cbc1c8fa5cf3b3febbbfabf22f359583

export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$PWD/target/qwen-reference"}
export RAYON_NUM_THREADS=2 TOKENIZERS_PARALLELISM=false
if [[ ${AIV_OFFLINE:-0} == 1 || ${AIV_FETCH:-0} != 1 ]]; then export CARGO_NET_OFFLINE=true; fi
cargo build --manifest-path "$suite/Cargo.toml" --locked --release
tools=$(cd "$CARGO_TARGET_DIR/release" && pwd)
cases="$suite/fixtures/cases.jsonl"
case ${1:-} in
  "")
    mkdir -p target
    out=$(mktemp -d "$PWD/target/qwen-parity.XXXXXX")
    echo "Captures in $out"
    cp "$cases" "$out/cases.jsonl"
    "$kit" build examples/qwen --target aarch64-linux --freestanding
    cp examples/qwen/build/infer.elf "$out/infer"
    AIVK="$kit" bash "$suite/trace.sh" "$out/trace"
    shasum -a 256 "$out/infer" "$out/trace/build/infer.elf" "$cases"
    "$tools/oracle" "$cache" "$cache/tokenizer_config.json" "$cases" "$out" | tee "$out/candle.log"
    bash "$suite/capture.sh" "$cache" "$out/trace/build/infer.elf" "$out" native | tee "$out/native.log"
    bash "$suite/capture.sh" "$cache" "$out/infer" "$out" shipped | tee "$out/shipped.log"
    ;;
  --compare-only) out=$(cd "${2:?specify a capture directory}" && pwd) ;;
  *) echo 'Usage: check.sh [--compare-only CAPTURE_DIR]' >&2; exit 2 ;;
esac
cmp "$cases" "$out/cases.jsonl"
(cd "$out" && "$tools/audit" "$cache/tokenizer.json" "$cases" | tee audit.log)
