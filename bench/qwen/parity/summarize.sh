#!/usr/bin/env bash
# Refuse to compare a shorter answer to a longer one.
set -euo pipefail
dir=$(cd "$(dirname "$0")" && pwd)
cd "${1:?pass benchmark directory}"
for version in before after; do
  for name in greedy-es long-start long-decode; do
    for i in 1 2 3; do
      jq -esc --arg n "$name" --argjson i "$i" -f "$dir/metrics.jq" "$version/$name-$i.jsonl"
    done
  done > "$version.samples.jsonl"
done
for name in greedy-es long-start long-decode;do
  for i in 1 2 3;do
    cmp <(jq -cS 'del(.elapsedMs)' "before/$name-1.jsonl") \
        <(jq -cS 'del(.elapsedMs)' "before/$name-$i.jsonl")
    cmp <(jq -cS 'del(.elapsedMs)' "before/$name-1.jsonl") \
        <(jq -cS 'del(.elapsedMs)' "after/$name-$i.jsonl")
  done
done
jq -sn --slurpfile b before.samples.jsonl --slurpfile a after.samples.jsonl '
  def stats($items;$key):
    [$items[] | select(.id==$key)] as $runs |
    if ($runs|map(.run)|sort)!=[1,2,3] then error("three trials required") else
    {first:($runs|map(.first)|sort|.[1]),final:($runs|map(.final)|sort|.[1]),rate:($runs|map(.rate)|sort|.[1])} end;
  [($b|unique_by(.id))[] as $r |
    stats($b;$r.id) as $old | stats($a;$r.id) as $new |
    {id:$r.id,prompt:$r.in,tokens:$r.out,before:$old,after:$new,
     first_speedup:($old.first/$new.first),total_speedup:($old.final/$new.final),
     total_reduction_percent:(100*(1-$new.final/$old.final)),rate_speedup:($new.rate/$old.rate)}]
' | tee summary.json
