#!/usr/bin/env bash
# A fresh process for every prompt, with the same single-CPU limit.
set -euo pipefail
dir=$(cd "$(dirname "$0")" && pwd)
model=$(cd "${1:?pass model directory}" && pwd)
elf=$(cd "$(dirname "${2:?pass Aiv ELF}")" && pwd)/$(basename "$2")
out=${3:?pass output directory}
kind=${4:?pass native or shipped}
[[ $kind == native || $kind == shipped ]]
cases=${5:-$dir/fixtures/cases.jsonl}
# The parity driver can share the read-only model. Timing trials use measure.sh instead.
jobs=${AIV_QWEN_JOBS:-2}
[[ $jobs =~ ^[1-4]$ ]] || { echo 'AIV_QWEN_JOBS must be between 1 and 4.' >&2; exit 64; }
# Each worker owns a separate output file. Reject duplicate names before starting any worker.
jq -Rne '[inputs | fromjson] | length > 0 and (map(.id) | unique | length) == length and
  all(.[]; (.id | test("^[a-z0-9-]+$")) and .system == "Responde en español en una frase breve.")' \
  "$cases" >/dev/null || { echo 'Expected unique prompt IDs and the same system instruction.' >&2; exit 1; }
image=rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
mkdir -p "$out/$kind"
capture() {
  local line=$1 name=$2 file err n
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
}

# Wait in input order for a stable log, including on Bash versions without wait -n.
first=0
next=0
failed=0
finish_one() {
  local name=${names[first]}
  if wait "${pids[first]}"; then
    printf '%s  ' "$name"
    tail -1 "$out/$kind/$name.jsonl"
  else
    echo "Capture failed: $kind/$name" >&2
    failed=1
  fi
  first=$((first + 1))
}
while IFS= read -r line || [[ -n $line ]]; do
  names[next]=$(jq -er '.id' <<<"$line")
  capture "$line" "${names[next]}" &
  pids[next]=$!
  next=$((next + 1))
  if ((next - first >= jobs)); then finish_one; fi
  if ((failed)); then break; fi
done < "$cases"
while ((first < next)); do finish_one; done
exit "$failed"
