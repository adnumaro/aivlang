#!/usr/bin/env bash
# Observe the real input IDs, pre-decoding choices and tied projection.
# Only this temporary build writes diagnostics, never the shipped program.
set -euo pipefail
cd "$(dirname "$0")/../../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
stage=${1:?pass an absolute trace project directory}
mkdir -p "$stage/src"
cp examples/qwen/aiv.toml "$stage/"
cp examples/qwen/src/{bpe,nfc,nfc_data,weights}.aivl "$stage/src/"
sed '/^advance job ids pos token!Machine,Print =$/a\
  let _ = #{input: token} |> machine.dump print
/^decode job id pos count raw visible!Machine,Print =$/a\
  let _ = #{output: id} |> machine.dump print
' examples/qwen/src/infer.aivl > "$stage/src/infer.aivl"
sed -e 's/^  let best = argmax(/  let winner = argmax(/' \
    -e '/^  let winner = argmax(/a\
  let best = write_scores(scores,151936*4,winner)\
  best < 0 -> best
' examples/qwen/src/transformer.aivl > "$stage/src/transformer.aivl"
cat >> "$stage/src/transformer.aivl" <<'AIV'

write_scores p left result!Machine =
  left == 0 -> result
  _ -> next_write(p,left,result,machine.sys(64,2,p,left,0,0,0))

next_write p left result wrote!Machine =
  wrote == 0-4 -> write_scores(p,left,result)
  wrote <= 0 -> 0-1
  _ -> write_scores(p+wrote,left-wrote,result)
AIV
test "$(grep -c '#{input: token} |> machine.dump print' "$stage/src/infer.aivl")" = 1
test "$(grep -c '#{output: id} |> machine.dump print' "$stage/src/infer.aivl")" = 1
test "$(grep -c 'let best = write_scores(' "$stage/src/transformer.aivl")" = 1
"$kit" build "$stage" --target aarch64-linux --freestanding
