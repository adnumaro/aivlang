#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
source bench/arm64/strings/common.sh
dir=$(mktemp -d "$PWD/target/string-parity.XXXXXX")
echo "String captures in $dir"

project="$dir/portable"
mkdir -p "$project/src"
cp -R "$fixture"/{aiv.toml,contracts} "$project/"
cp "$fixture"/{cases,main}.aivl "$project/src/"
"$kit" build "$project"
escript "$project/build/main.escript" > "$dir/otp"
"$kit" build "$project" "${flags[@]}"
run_arm "$project/build/main.elf" > "$dir/arm"

expected raw > "$dir/expected"
for target in otp arm; do
    test "$(wc -l < "$dir/$target")" -eq 12
    head -n 10 "$dir/$target" > "$dir/$target.raw"
    cmp "$dir/expected" "$dir/$target.raw"
done
cmp "$dir/otp.raw" "$dir/arm.raw"
echo 'Raw strings, exact keys, scalar and UTF-16 counts passed. All 10 rows match byte for byte.'

printf ' \xcc\x81e\nmatch\n' > "$dir/expected.helpers"
tail -n 2 "$dir/otp" | cmp - "$dir/expected.helpers"
cmp "$dir/otp" "$dir/arm"
echo 'The combining-mark trim and caseless Greek match agree with OTP.'

invalid() {
    local label=$1 expected=$2 file where target
    for target in otp arm; do
        where="$dir/$label-$target"
        mkdir -p "$where/src"
        cp -R "$fixture"/{aiv.toml,contracts} "$where/"
        file="$where/src/main.aivl"
        if [[ $expected == P001 ]]; then
            printf 'main!Print = print("%s")\n' "$3" > "$file"
        else
            printf 'main!Print = print("%b")\n' "$3" > "$file"
        fi
        local build=("$kit" build "$where")
        if [[ $target == arm ]]; then build+=("${flags[@]}"); fi
        if "${build[@]}" >"$where/build.log" 2>&1; then
            echo "Unexpected acceptance of $label by $target" >&2
            exit 1
        fi
        grep -q "^$expected " "$where/build.log" || { cat "$where/build.log" >&2; exit 1; }
        test ! -e "$where/build/main.escript" && test ! -e "$where/build/main.elf" || exit 1
    done
    echo "$label rejected by both builds ($expected)"
}
invalid high-surrogate P001 '\u{D800}'
invalid low-surrogate P001 '\u{DFFF}'
invalid beyond-range P001 '\u{110000}'
invalid overlong IO01 '\xc0\xaf'
invalid truncated IO01 '\xc3'
invalid encoded-surrogate IO01 '\xed\xa0\x80'
invalid above-max IO01 '\xf4\x90\x80\x80'

# Pattern matching is a separate capability from concatenation.
prefix="$dir/prefix"
mkdir -p "$prefix/src"
cp "$fixture/prefix.aivl" "$prefix/src/main.aivl"
echo 'entry = "main"' > "$prefix/aiv.toml"
"$kit" form modules/main --project "$prefix" exports=main imports=aiv/console grants=Print
"$kit" build "$prefix"
escript "$prefix/build/main.escript" > "$prefix/otp"
{
    printf '\xf0\x9f\x92\xbb\nnone\n\nnone\n\xe6\x9d\xb1\x00\xe4\xba\xac\xf0\x9f\x92\xbb\nnone\nnone\nyes\n!\xce\xa9\n?\n'
    printf '\xce\xa9\n\xe4\xb8\xad\nnone\n\xf0\x9f\x92\xbb\n'
    printf '\xf0\x9f\xab\xa7\xce\xa9\xc3\xa9\n!a\x00\n\xce\xa9\xc3\xa9\nempty\n?!\n'
} | cmp - "$prefix/otp"
"$kit" build "$prefix" "${flags[@]}"
run_arm "$prefix/build/main.elf" > "$prefix/arm"
cmp "$prefix/otp" "$prefix/arm"
echo 'All 19 prefix pattern cases match OTP.'

# The bytes of a text, literal by literal.
cp "$fixture/bytes.aivl" "$prefix/src/main.aivl"
"$kit" build "$prefix"
escript "$prefix/build/main.escript" > "$prefix/otp"
test "$(sed -n 6p "$prefix/otp")" = 'tag more any'
test "$(sed -n 8p "$prefix/otp")" = 'other more any'
test "$(wc -l < "$prefix/otp")" -eq 12
"$kit" build "$prefix" "${flags[@]}"
run_arm "$prefix/build/main.elf" > "$prefix/arm"
cmp "$prefix/otp" "$prefix/arm"
echo 'All 12 texts match the same byte patterns on both targets.'
(cd "$dir" && shasum -a 256 otp.raw arm.raw prefix/otp prefix/arm)
