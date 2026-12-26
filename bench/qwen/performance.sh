#!/usr/bin/env bash
# Compare two uninstrumented executables on a fixed set of greedy prompts.
set -euo pipefail
old=$(cd "$(dirname "${1:?pass a baseline Linux ARM64 infer ELF}")" && pwd)/$(basename "$1")
cd "$(dirname "$0")/../.."
cache=${QWEN_CACHE:-"$PWD/target/qwen-cache"}
kit=${AIVK:-"$PWD/bin/native/aivk"}
examples/qwen/fetch.sh "$cache"
mkdir -p target
dir=$(mktemp -d "$PWD/target/qwen-timings.XXXXXX")
echo "Timings in $dir"
cp "$old" "$dir/old.elf"
"$kit" build examples/qwen --target aarch64-linux --freestanding
cp examples/qwen/build/infer.elf "$dir/new.elf"
scripts=bench/qwen/parity
bash "$scripts/measure.sh" "$dir/old.elf" "$cache" "$dir/before" "$scripts/fixtures/cases.jsonl" | tee "$dir/before.jsonl"
bash "$scripts/measure.sh" "$dir/new.elf" "$cache" "$dir/after" "$scripts/fixtures/cases.jsonl" | tee "$dir/after.jsonl"
bash "$scripts/summarize.sh" "$dir"
