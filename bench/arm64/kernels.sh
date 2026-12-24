#!/usr/bin/env bash
# Compare the original Kit with the current one in six alternating pairs.
# Each case checks every output lane against the same fixed SHA-256 digest.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
before=${1:?pass an earlier aivk that reads this syntax}
after=${AIVK:-"$root/bin/native/aivk"}
out=${2:?pass a new output directory}
image=rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
expected=825b82f3afaf4aa909a6724453bc5ec3da8e61c82695123f76e71a9421be007a
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(cd "$out" && pwd)
digest() { shasum -a 256 "$1" | awk '{print $1}'; }
build_case() {
    local name=$1 compiler=$2 suffix=$3
    local project="$out/$name"
    mkdir -p "$project/src"
    cp -R "$root/examples/arm64/"{contracts,aiv.toml} "$project/"
    "$after" form modules/main --project "$project" imports+=aiv/json
    {
        cat "$root/bench/arm64/kernels.aivl"
        echo
        cat "$root/bench/arm64/$suffix.aivl"
    } > "$project/src/main.aivl"
    "$compiler" build "$project" --target aarch64-linux --freestanding
    jq -cn --arg arm "$name" --arg kit "$(digest "$compiler")" \
        --arg elf "$(digest "$project/build/main.elf")" --arg image "$image" \
        '{arm:$arm,kit_sha256:$kit,elf_sha256:$elf,image:$image}' >> "$out/builds.jsonl"
}
measure() {
    local name=$1 pair=$2
    local prefix="$out/$name/$pair"
    docker run --rm --pull=never --platform linux/arm64 --network none --read-only --cpus=1 \
        --user 10002:10002 --cap-drop ALL --security-opt no-new-privileges \
        --mount "type=bind,src=$out/$name/build/main.elf,dst=/entry,readonly" \
        --entrypoint /entry "$image" > "$prefix.jsonl" 2> "$prefix.f32"
    test "$(wc -c < "$prefix.f32")" -eq 55296
    test "$(digest "$prefix.f32")" = "$expected"
    cmp "$out/before/1.f32" "$prefix.f32"
    jq -es 'map(.kernel)==["projection-896","projection-4864","scores-64","values-64"] and
        map(.iterations)==[96,96,256,64] and map(.bytes)==[19456,3584,28672,3584] and
        all(.[]; .ns>0)' "$prefix.jsonl" >/dev/null
    jq -c --arg name "$name" --argjson pair "$pair" --arg hash "$expected" \
        '.+{arm:$name,pair:$pair,output_sha256:$hash}' "$prefix.jsonl" >> "$out/samples.jsonl"
}
build_case before "$before" scalar
build_case after "$after" simd
for pair in 1 2 3 4 5 6; do
    if (( pair % 2 )); then
        measure before "$pair"
        measure after "$pair"
    else
        measure after "$pair"
        measure before "$pair"
    fi
done
jq -s '
    def median: sort | if length==6 then (.[2]+.[3])/2 else error("Incomplete trials") end;
    group_by(.kernel) | map(
        (map(select(.arm=="before")|.ns/.iterations)|median) as $before |
        (map(select(.arm=="after")|.ns/.iterations)|median) as $after |
        {kernel:.[0].kernel, before_ns:$before, after_ns:$after,
         speedup:($before/$after), reduction_percent:((1-$after/$before)*100)}
    )' "$out/samples.jsonl" | tee "$out/summary.json"
