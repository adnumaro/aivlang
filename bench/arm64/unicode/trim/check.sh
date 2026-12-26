#!/bin/bash
# OTP 29 / Unicode 17. Check the packed table and the same Aiv source on both targets.
set -euo pipefail
cd "$(dirname "$0")/../../../.."
source bench/arm64/strings/common.sh
dir=$(mktemp -d "$PWD/target/trim-check.XXXXXX")
trap 'rm -r "$dir"' EXIT
mkdir -p "$dir/src"
escript bench/arm64/unicode/trim/generate.escript "$dir/src/probes.aivl" > "$dir/equations"
tail -n 3 runtime/native/grapheme.aivl | cmp "$dir/equations" -
cp bench/arm64/unicode/trim/check.aivl "$dir/src/"
echo 'entry = "check"' > "$dir/aiv.toml"
bin/aivk form modules/check --project "$dir" exports=main imports=aiv/console,aiv/json,probes calls=any grants=Print
bin/aivk form modules/probes --project "$dir" exports=neighbors
"$kit" build "$dir"
escript "$dir/build/check.escript" > "$dir/otp"
"$kit" build "$dir" "${flags[@]}"
run_arm "$dir/build/check.elf" > "$dir/arm"
cmp "$dir/otp" "$dir/arm"
head -n 1 "$dir/otp" | grep -Fx 'controls passed'
test "$(wc -l < "$dir/otp")" -eq 3218
echo 'OTP and ARM64 agree on 3217 trim probes with leading, trailing and CRLF boundaries.'
