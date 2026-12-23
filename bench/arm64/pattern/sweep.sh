#!/bin/bash
# Ask OTP and ARM64 for every pattern of up to three tokens. A pattern may be
# refused. An answer must be the one that OTP gives. The program judges each
# pattern in a process of its own and prints 1 or 0 for each text, R after status
# 118 and X after anything else.
set -euo pipefail
cd "$(dirname "$0")/../../.."
source bench/arm64/strings/common.sh
docker() { shift; command docker run -i "$@"; } # run_arm passes no input on
dir=$(mktemp -d "$PWD/target/pattern-sweep.XXXXXX")
trap 'rm -r "$dir"' EXIT
cp -R bench/arm64/pattern/sweep "$dir/project"
"$kit" build "$dir/project" "${flags[@]}" > /dev/null
escript bench/arm64/pattern/sweep.escript write "$dir/in"
run_arm "$dir/project/build/main.elf" < "$dir/in" > "$dir/out" 2> /dev/null
escript bench/arm64/pattern/sweep.escript judge "$dir/in" "$dir/out"
