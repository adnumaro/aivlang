#!/bin/bash
# Replay check-targets on OTP and Linux ARM64. Needs the native Kit, OTP, jq and
# Linux ARM64 or Docker with the pinned image of bench/arm64/check.sh cached.
set -euo pipefail
cd "$(dirname "$0")/../../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
export ERL_FLAGS=${ERL_FLAGS:-'+S 2:2'}
here=bench/arm64/targets
mkdir -p target
stage=$(mktemp -d "$PWD/target/targets-check.XXXXXX")
trap 'rm -r "$stage"' EXIT

# A record service and its eight cases agree. The project stays untouched.
"$kit" check-targets examples/records --cases tools/cli/tests/fixtures/rule_records.json > "$stage/records"
test "$(jq -c '[.ok, .cases, .differences]' "$stage/records")" = '[true,8,[]]'
test ! -e examples/records/build

# OTP alone accepts every edge case as written.
"$kit" check-rule "$here/edges" --cases "$here/edges.json" > "$stage/otp"
test "$(jq .ok "$stage/otp")" = true

# Both targets together report ten of the eighteen.
status=0
"$kit" check-targets "$here/edges" --cases "$here/edges.json" 2> "$stage/edges" || status=$?
test "$status" = 1
test "$(jq -c '[.code, .details.cases, .details.stopped]' "$stage/edges")" = '["N006",18,{"arm64":3,"otp":0}]'
jq -r '.details.differences[] | "\(.operation) · \(.case.name) · OTP \(.otp.answer) · ARM64 \(.arm64.answer // "stopped \(.arm64.stopped)")"' "$stage/edges" > "$stage/differences"
diff -u "$here/edges.txt" "$stage/differences"

# One record answer holds every shape the check can print. A Float constant
# makes the two answers differ, so the report shows both texts in full.
status=0
"$kit" check-targets "$here/shapes" --cases "$here/shapes.json" 2> "$stage/shapes" || status=$?
test "$status" = 1
jq -r '.details.differences[] | "\(.case.name)\nOTP \(.otp.answer)\nARM64 \(.arm64.answer)"' "$stage/shapes" > "$stage/printed"
diff -u "$here/shapes.txt" "$stage/printed"

# Two answers that print alike without lengths, and an answer that holds the
# old mark between cases. Both passed on 3c9445d. A stop on both is no answer.
for input in alike mark; do
    status=0
    "$kit" check-targets bench/escapes/targets --cases "bench/escapes/targets/$input.json" 2> "$stage/$input" || status=$?
    test "$status" = 1
done
test "$(jq -c '[.code, .details.differences[].case.name]' "$stage/alike")" = '["N006","one tag on OTP, two tags on ARM64"]'
test "$(jq -c '[.code, .details.differences[].case.name]' "$stage/mark")" = '["N006","stops","differs"]'

# Long answers do not fill the ARM64 arena and cases share no process. On
# 3c9445d and c6eecb1 the third and the fourth case stopped with status 120.
"$kit" check-targets bench/escapes/targets --cases bench/escapes/targets/long.json > "$stage/long"
test "$(jq -c '[.ok, .cases, .unfinished]' "$stage/long")" = '[true,4,[]]'

# The rule and its types share a last name.
"$kit" check-targets bench/escapes/shop --cases bench/escapes/shop/one.json > "$stage/shop"
test "$(jq -c '[.ok, .cases]' "$stage/shop")" = '[true,1]'

# Every case has a verdict of its own, whatever happens to the others. The first
# input takes more than 1 MiB of code to build. The second has the wrong type.
jq -c '.[0].cases[0].given.order.units = [range(32000) | 1] | .[0].cases += [.[0].cases[0] | .name = "wrong type" | .given.order.units = ["x"]]' \
    bench/escapes/orders/many.json > "$stage/orders.json"
status=0
"$kit" check-targets bench/escapes/orders --cases "$stage/orders.json" 2> "$stage/orders" || status=$?
test "$status" = 1
test "$(jq -c '[.code, [.details.results[].verdict], .details.unfinished[].error.code]' "$stage/orders")" = '["N006",["agree","differ","unfinished"],"K001"]'

# A pattern escape in a direct literal is refused before anything runs.
status=0
"$kit" check-targets "$here/refused" --cases "$here/refused.json" 2> "$stage/refused" || status=$?
test "$status" = 1
test "$(jq -r .code "$stage/refused")" = N005
echo 'OTP and ARM64 agree on the record cases. All ten planted differences were reported.'
