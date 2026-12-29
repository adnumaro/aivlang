#!/bin/bash
# Compare the Float of a rule on OTP and ARM64 by every bit of its results.
# The rows are generated from awkward and random numbers, always the same ones.
# Usage: floats.sh [EMPTY_DIRECTORY]
set -euo pipefail
cd "$(dirname "$0")/../../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
export ERL_FLAGS=${ERL_FLAGS:-'+S 2:2'}
here=bench/arm64/targets
if [ $# = 1 ]; then stage=$1; else
    mkdir -p target
    stage=$(mktemp -d "$PWD/target/floats.XXXXXX")
    trap 'rm -r "$stage"' EXIT
fi
cp -R "$here/floats" "$stage/rule"
read -r results relations <<< "$(escript "$here/floats.escript" "$stage/rule/src/rows.aivl")"

# Every row must hold on OTP too, so a wrong row cannot pass as an agreement.
jq -n --argjson results "$results" --argjson relations "$relations" '
  def cases($name; $bounds): {operation: "rule.\($name)", actor: "order.buyer", cases: [$bounds[]
    | {name: "\($name) \(.[0])", actor: "ana", expect: true, given: {order: {first: .[0], last: .[1]}}}]};
  def parts($rows): [range(0; 8) | [($rows * . / 8 | floor) + 1, ($rows * (. + 1) / 8 | floor)]];
  def each($n): [range(1; $n + 1) | [., 0]];
  [cases("computed"; parts($results)), cases("ordered"; parts($relations)),
   cases("divided"; each(5)), cases("held"; each(5)), cases("alike"; each(4)), cases("stops"; [[10, 0]])]' > "$stage/cases.json"
"$kit" check-rule "$stage/rule" --cases "$stage/cases.json" > "$stage/otp" || { cat "$stage/otp"; exit 1; }
"$kit" check-targets "$stage/rule" --cases "$stage/cases.json" > "$stage/both" || { cat "$stage/both"; exit 1; }
test "$(jq .ok "$stage/both")" = true

# A result that is not finite stops both targets.
# Each overflowing numerator must stop independently, even with a zero divisor.
jq -n '[{operation: "rule.stops", actor: "order.buyer", cases: [range(1; 10) | {name: "\(.)", actor: "ana", expect: true, given: {order: {first: ., last: 0}}}]}]' > "$stage/stops.json"
status=0
"$kit" check-targets "$stage/rule" --cases "$stage/stops.json" 2> "$stage/stopped" || status=$?
test "$status" = 1
test "$(jq -c '[.details.differences[] | [.otp.stopped, .arm64.stopped]] | [length, unique]' "$stage/stopped")" = '[9,[["badarith",123]]]'
echo "$((results + relations)) generated Float rows agree in every bit. Nine results that are not finite stop both targets."
