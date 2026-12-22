#!/usr/bin/env bash
# A fresh process for every prompt, with the same single-CPU limit.
set -euo pipefail
dir=$(cd "$(dirname "$0")" && pwd)
model=$(cd "${1:?pass model directory}" && pwd)
elf=$(cd "$(dirname "${2:?pass Aiv ELF}")" && pwd)/$(basename "$2")
out=${3:?pass output directory}
kind=${4:?pass native or shipped}
[[ $kind == native || $kind == shipped ]]
image=rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
mkdir -p "$out/$kind"
while IFS= read -r line;do
  name=$(jq -er '.id|select(test("^[a-z0-9-]+$"))' <<<"$line")
  jq -e '.system=="Responde en español en una frase breve."' <<< "$line" >/dev/null
  file="$out/$kind/$name"
  err="$file.stderr"
  if [[ $kind == native ]];then err="$file.f32";fi
  jq -c '{id:3,prompt,limit,k,temp,p,seed}' <<< "$line" |
    docker run --pull=never --rm --platform linux/arm64 --network none --read-only --cpus=1 \
    --user 10002:10002 --cap-drop ALL --security-opt no-new-privileges \
    --mount "type=bind,src=$model,dst=/model,readonly" \
    --mount "type=bind,src=$elf,dst=/infer,readonly" --entrypoint /infer -i "$image" \
    > "$file.jsonl" 2> "$err"
  jq -es 'length>0 and last.done==true and last.error==null' "$file.jsonl" >/dev/null
  if [[ $kind == native ]];then
    n=$(jq -s '[.[]|select(has("output"))]|length' "$file.jsonl")
    test "$n" -gt 0 && test "$(wc -c < "$err")" -eq "$((n*151936*4))" || exit 1
  else
    test ! -s "$err"
    rm "$err"
  fi
  printf '%s  ' "$name"
  tail -1 "$file.jsonl"
done < "${5:-$dir/fixtures/cases.jsonl}"
