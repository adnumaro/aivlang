#!/bin/bash
# Keep the portable source identical for both targets. Run the NFC lab separately.
set -euo pipefail
cd "$(dirname "$0")/../.."
kit=${AIVK:-"$PWD/bin/aivk"}
export ERL_FLAGS=${ERL_FLAGS:-'+S 2:2'}
mkdir -p target
dir=$(mktemp -d "$PWD/target/string-parity.XXXXXX")
echo "String captures in $dir"
fixture=bench/arm64/strings
flags=(--target aarch64-linux --freestanding)
run_arm() {
    if [[ $(uname -sm) == 'Linux aarch64' ]]; then
        "$1"
    else
        docker run --rm --pull=never --platform linux/arm64 --network none --read-only \
            --cpus=1 --user 10002:10002 --cap-drop ALL --security-opt no-new-privileges \
            --mount "type=bind,src=$1,dst=/entry,readonly" \
            --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
    fi
}

project="$dir/portable"
mkdir -p "$project/src"
cp "$fixture/aiv.toml" "$project/"
cp "$fixture"/{cases,main}.aivl "$project/src/"
"$kit" build "$project"
escript "$project/build/main.escript" > "$dir/otp"
"$kit" build "$project" "${flags[@]}"
run_arm "$project/build/main.elf" > "$dir/arm"

# Independent UTF-8 bytes. Never put output containing NUL into shell variables.
expected() {
    printf '\xc3\xa9\n'
    if [[ $1 == nfc ]]; then printf '\xc3\xa9\n\xc3\xa9\n'
    else printf 'e\xcc\x81\ne\xcc\x81\n'; fi
    printf '\xe6\x9d\xb1\xe4\xba\xac\n\xf0\x9f\x98\x80\n'
    printf '\xf0\x9f\x91\xa9\xe2\x80\x8d\xf0\x9f\x92\xbb\n'
    if [[ $1 == nfc ]]; then printf '\xea\xb0\x80\n'
    else printf '\xe1\x84\x80\xe1\x85\xa1\n'; fi
    printf '1234567\x00\xf0\x9f\x8c\x8dabcd\n\xef\xbf\xbd\n\xf4\x8f\xbf\xbf\n'
}
expected raw > "$dir/expected"
for target in otp arm; do
    test "$(wc -l < "$dir/$target")" -eq 12
    head -n 10 "$dir/$target" > "$dir/$target.raw"
    cmp "$dir/expected" "$dir/$target.raw"
done
cmp "$dir/otp.raw" "$dir/arm.raw"
echo 'Raw strings, exact keys, scalar and UTF-16 counts passed. All 10 rows match byte for byte.'

# Two scope probes. Allow a future fix, fail on any unrecognized outcome.
probe() {
    local row=$1 label=$2
    printf '%b\n' "$3" > "$dir/$label.expected"
    printf '%b\n' "$4" > "$dir/$label.known"
    for target in otp arm; do
        tail -n 2 "$dir/$target" | sed -n "${row}p" > "$dir/$label.$target"
    done
    cmp "$dir/$label.expected" "$dir/$label.otp"
    if cmp -s "$dir/$label.otp" "$dir/$label.arm"; then
        echo "$label matches OTP"
    else
        cmp "$dir/$label.known" "$dir/$label.arm"
        echo "Known difference in $label"
    fi
}
probe 1 trim ' \xcc\x81e' '\xcc\x81e'
probe 2 caseless-greek match miss

invalid() {
    local label=$1 expected=$2 file where target
    for target in otp arm; do
        where="$dir/$label-$target"
        mkdir -p "$where/src"
        cp "$fixture/aiv.toml" "$where/"
        file="$where/src/main.aivl"
        if [[ $expected == P001 ]]; then
            printf 'main!Print = ~p"%s"\n' "$3" > "$file"
        else
            printf 'main!Print = ~p"%b"\n' "$3" > "$file"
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
cat > "$prefix/aiv.toml" <<'END'
edition = 4
entry = "main"
[modules.main]
imports = ["aiv/console"]
exports = ["main"]
grants = ["Print"]
END
"$kit" build "$prefix"
escript "$prefix/build/main.escript" > "$prefix/otp"
printf '\xf0\x9f\x92\xbb\nnone\n' | cmp - "$prefix/otp"
if "$kit" build "$prefix" "${flags[@]}" > "$prefix/build.log" 2>&1; then
    run_arm "$prefix/build/main.elf" > "$prefix/arm"
    cmp "$prefix/otp" "$prefix/arm"
    echo 'Prefix patterns match OTP'
else
    grep -q '^N003 .*Unsupported native pattern' "$prefix/build.log"
    test ! -e "$prefix/build/main.elf"
    echo 'Known difference in prefix patterns (N003)'
fi

# The host reference and the native Unicode 17 adapter are test-only controls.
(cd "$dir" && erl -noshell -eval '
    {ok, Raw} = file:read_file("otp.raw"),
    ok = file:write_file("otp.nfc", unicode:characters_to_nfc_binary(Raw)),
    halt().')
lab="$dir/explicit"
mkdir -p "$lab/src"
cp "$fixture"/{cases,lab}.aivl examples/qwen/src/{nfc,nfc_data}.aivl "$lab/src/"
cat > "$lab/aiv.toml" <<'END'
edition = 4
entry = "lab"
[modules.lab]
imports = ["aiv/console","aiv/machine","cases","nfc"]
grants = ["Machine","Print"]
exports = ["main"]
[modules.cases]
imports = ["aiv/json"]
exports = ["rows"]
END
sed -n '/^\[modules.nfc\]/,/^\[modules.transformer\]/ { /^\[modules.transformer\]/!p; }' examples/qwen/aiv.toml >> "$lab/aiv.toml"
"$kit" build "$lab" "${flags[@]}"
run_arm "$lab/build/lab.elf" > "$dir/arm.nfc"
expected nfc > "$dir/expected.nfc"
cmp "$dir/expected.nfc" "$dir/otp.nfc"
cmp "$dir/otp.nfc" "$dir/arm.nfc"
echo 'Explicit NFC matched all 10 expected rows. Two decomposed accents and one Hangul sequence changed.'
(cd "$dir" && shasum -a 256 otp.raw arm.raw otp.nfc arm.nfc)
