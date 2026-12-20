#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../../../.."
source bench/arm64/strings/common.sh
dir=$(mktemp -d "$PWD/target/recovery.XXXXXX")
echo "Recovery captures in $dir"
gate=bench/arm64/pattern/recovery
bash "$gate/widths.sh" | cmp - "$gate/src/widths.aivl"
mkdir -p "$dir/src"
cp "$gate"/src/*.aivl "$gate/replay.aivl" "$dir/src/"
sed 's/^entry = "gate"/entry = "replay"/' "$gate/aiv.toml" > "$dir/aiv.toml"
cat >> "$dir/aiv.toml" <<'END'

[modules.replay]
imports = ["aiv/console","aiv/json","gate"]
exports = ["main"]
grants = ["Print"]
END
{
    printf '%s\n' hit hit too_long miss too_long hit too_long miss too_long hit too_long hit miss
    printf '%s\n' miss too_long hit too_long
    printf 'too_long\n%.0s' {1..20}
    printf '%s\n' hit miss
} > "$dir/expected"
"$kit" build "$dir"
escript "$dir/build/replay.escript" > "$dir/otp"
cmp "$dir/expected" "$dir/otp"
"$kit" build "$dir" "${flags[@]}"
run_arm "$dir/build/replay.elf" > "$dir/arm" 2> "$dir/arm.err"
test ! -s "$dir/arm.err"
cmp "$dir/otp" "$dir/arm"
echo '39 ordered calls, including a hit and a miss after 20 consecutive rejections, passed on both targets.'
