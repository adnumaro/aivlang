#!/usr/bin/env bash
# Identical CPU allocation, untraced ELF and no instrumentation on either side.
set -euo pipefail
dir=$(cd "$(dirname "$0")" && pwd)
elf=$(cd "$(dirname "$1")"&&pwd)/$(basename "$1")
model=$(cd "$2"&&pwd)
out=$3
cases=$4
mkdir -p "$out"
shasum -a 256 "$elf" | awk '{print $1}' > "$out/elf.sha256"
image=rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
for i in 1 2 3;do
for name in greedy-es long-start long-decode;do
  req=$(jq -c --arg n "$name" 'select(.id==$n)|{id:3,prompt,limit}' "$cases")
  file="$out/$name-$i.jsonl"
  printf '%s\n' "$req" |
  docker run --pull=never --rm --platform linux/arm64 --network none --read-only --cpus=1 --user 10002:10002 --cap-drop ALL --security-opt no-new-privileges \
  --mount "type=bind,src=$model,dst=/model,readonly" \
  --mount "type=bind,src=$elf,dst=/infer,readonly" --entrypoint /infer -i "$image" > "$file"
  jq -esc --arg n "$name" --argjson i "$i" -f "$dir/metrics.jq" "$file"
done
done
