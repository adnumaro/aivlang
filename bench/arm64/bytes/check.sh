#!/bin/bash
# Compare the same Edition 4 program with independent UTF-8 byte and scalar counts.
set -euo pipefail
cd "$(dirname "$0")/../../.."
source bench/arm64/strings/common.sh
dir=$(mktemp -d "$PWD/target/bytes-check.XXXXXX")
trap 'rm -r "$dir"' EXIT
mkdir -p "$dir/src"
cp bench/arm64/bytes/main.aivl "$dir/src/"
cat > "$dir/aiv.toml" <<'END'
edition = 4
entry = "main"
[modules.main]
imports = ["aiv/console","aiv/text"]
exports = ["main"]
grants = ["Print"]
END

# Each row is label, UTF-8 bytes, Unicode scalars. All three Latin rows
# have 2048 scalars, even as the last scalar crosses the 4096-byte limit.
cat > "$dir/expected" <<'END'
empty 0 0
nul 1 1
embedded-nul 4 3
composed 2 1
decomposed 3 2
joined 3 2
widths 15 6
noncharacter-fffe 3 1
noncharacter-ffff 3 1
supplementary 4 1
max-scalar 4 1
emoji-zwj 11 3
ascii 4095 4095
ascii 4096 4096
ascii 4097 4097
latin 4095 2048
latin 4096 2048
latin 4097 2048
cjk 4095 1365
cjk 4096 1366
cjk 4097 1366
combining 4095 2730
combining 4096 2731
combining 4097 2732
emoji 4095 1024
emoji 4096 1024
emoji 4097 1025
END

"$kit" build "$dir"
escript "$dir/build/main.escript" > "$dir/otp"
"$kit" build "$dir" "${flags[@]}"
run_arm "$dir/build/main.elf" > "$dir/arm"
diff -u "$dir/expected" "$dir/otp"
diff -u "$dir/expected" "$dir/arm"
echo 'OTP and ARM64 passed 27 UTF-8 byte and scalar checks including 4095, 4096 and 4097 bytes.'

# Check the public spelling and type on both targets with no grants.
mkdir -p "$dir/rejected/src"
cat > "$dir/rejected/aiv.toml" <<'END'
edition = 4
entry = "main"
[modules.main]
imports = ["aiv/json","aiv/text"]
exports = ["main"]
END
for expression in 'text.bytes(42)' 'text.byte_size("")' 'json.bytes("")'; do
    printf 'main = %s\n' "$expression" > "$dir/rejected/src/main.aivl"
    for target in otp arm; do
        build=("$kit" build "$dir/rejected")
        if [[ $target == arm ]]; then build+=("${flags[@]}"); fi
        if "${build[@]}" > "$dir/log" 2>&1; then
            echo "Unexpected acceptance of $expression on $target" >&2
            exit 1
        fi
        grep -q '^T001 ' "$dir/log" || { cat "$dir/log" >&2; exit 1; }
    done
done
echo 'Both builds rejected a non-string and two undeclared aliases.'
