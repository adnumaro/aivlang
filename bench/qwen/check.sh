#!/bin/bash
# Model verification on an ARM64 CPU. The model container has no network.
set -euo pipefail
cd "$(dirname "$0")/../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
cache=${QWEN_CACHE:-"$PWD/target/qwen-cache"}
examples/qwen/fetch.sh "$cache"
cache=$(cd "$cache" && pwd)
mkdir -p target
stage=$(mktemp -d "$PWD/target/aiv-qwen.XXXXXX")
trap 'rm -r "$stage"' EXIT
mkdir "$stage/src"
cp examples/qwen/src/{bpe,nfc,nfc_data}.aivl bench/qwen/tokenizer.aivl "$stage/src/"
cat >"$stage/aiv.toml" <<'END'
edition = 4
entry = "tokenizer"
[modules.tokenizer]
imports = ["aiv/console","aiv/machine","bpe"]
exports = ["main"]
grants = ["Machine","Print"]
END
sed -n '/^\[modules.bpe\]/,/^\[modules.transformer\]/ { /^\[modules.transformer\]/!p; }' examples/qwen/aiv.toml >> "$stage/aiv.toml"

run() {
    local exe=$1
    shift
    docker run --rm --platform linux/arm64 --cpus=1 --network none --read-only \
      --user 10002:10002 --cap-drop ALL --security-opt no-new-privileges \
      --mount "type=bind,src=$exe,dst=/entry,readonly" "$@" \
      --entrypoint /entry -i rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
}
PATH="" "$kit" build "$stage" --target aarch64-linux --freestanding
tokens=$(run "$stage/build/tokenizer.elf" --mount "type=bind,src=$cache/tokenizer.json,dst=/tokens,readonly")
echo "$tokens"
test "$tokens" = qwen-bpe-ok

PATH="" "$kit" build examples/qwen --target aarch64-linux --freestanding
exe="$PWD/examples/qwen/build/infer.elf"
status=0
run "$exe" </dev/null >"$stage/empty" || status=$?
test "$status" = 71
test ! -s "$stage/empty"
echo 'Missing weights produced exit 71 and no output.'
generate() {
    run "$exe" --mount "type=bind,src=$cache/tokenizer.json,dst=/model/tokenizer.json,readonly" \
               --mount "type=bind,src=$cache/model.safetensors,dst=/model/model.safetensors,readonly"
}
printf '%s\n' '{"id":7,"prompt":"¿Cuál es la capital de Francia?"}' |
    generate >"$stage/capital"
tail -1 "$stage/capital" | grep -E '"done":true.*"id":7.*"text":".*Par(i|í)s'
printf '%s\n' '{"id":8,"prompt":"Escribe un haiku sobre la luna.","limit":32}' |
    generate >"$stage/verse"
head -1 "$stage/verse" | grep -F '"done":false'
tail -1 "$stage/verse" | grep -E '"done":true.*"id":8.*"text":"[^"]+.*"tokens":[1-9][0-9]'
# Send one record per process. A second record cancels a running request.
reject() {
    local expected=$1 record=$2
    printf '%s\n' "$record" | generate >"$stage/rejection"
    test "$(wc -l < "$stage/rejection")" -eq 1
    grep -Fx "{\"done\":true,\"error\":\"$expected\",\"id\":9,\"text\":\"\"}" "$stage/rejection"
}
for option in '"k":0' '"k":65' '"p":0' '"temp":10001' '"seed":0' '"seed":2147483647' '"k":"1"'; do
    reject sampling "{\"id\":9,\"prompt\":\"hello\",$option}"
done
# This field fits the byte budget but leaves too few positions for the reply.
long=$(printf ' cat%.0s' {1..2000})
reject context "{\"id\":9,\"prompt\":\"$long\",\"limit\":128}"
echo 'Qwen checks passed.'
