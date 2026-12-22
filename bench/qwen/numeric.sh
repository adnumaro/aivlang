#!/bin/bash
# Model-independent tests for the actual Aiv transformer. Only the staged
# manifest exposes internal kernels. No checkpoint or tokenizer is required.
set -euo pipefail
cd "$(dirname "$0")/../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
mkdir -p target
stage=$(mktemp -d "$PWD/target/aiv-numeric.XXXXXX")
trap 'rm -r "$stage"' EXIT
mkdir "$stage/src"
cp examples/qwen/src/transformer.aivl bench/qwen/numeric.aivl "$stage/src/"
cat >"$stage/aiv.toml" <<'EOF'
edition = 4
entry = "numeric"

[modules.numeric]
imports = ["aiv/console","transformer","aiv/machine"]
grants = ["Machine","Print"]
exports = ["main"]

[modules.transformer]
imports = ["aiv/machine"]
grants = ["Machine"]
exports = ["init","step","rotate","rotary","cache","silu","decay","heads","argmax","configure","sample","residual","normalized","lookup","rms","swiglu","project"]
EOF
"$kit" build "$stage" --target aarch64-linux --freestanding
# The tests seed two KV groups, a future key outside the active window and
# four BF16 units packed into 0x3f803f803f803f80 for the matrix probes.
if [[ $(uname -sm) == 'Linux aarch64' ]]; then
    actual=$("$stage/build/numeric.elf")
else
    actual=$(docker run --rm --platform linux/arm64 --network none --read-only --cpus=1 \
        --mount "type=bind,src=$stage/build/numeric.elf,dst=/entry,readonly" \
        --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819)
fi
echo "$actual"
test "$actual" = transformer-ok
