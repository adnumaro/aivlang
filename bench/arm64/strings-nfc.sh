#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
source bench/arm64/strings/common.sh
dir=$(mktemp -d "$PWD/target/string-explicit.XXXXXX")
echo "String captures in $dir"

project="$dir/portable"
mkdir -p "$project/src"
cp -R "$fixture"/{aiv.toml,contracts} "$project/"
cp "$fixture"/{cases,main}.aivl "$project/src/"
"$kit" build "$project"
escript "$project/build/main.escript" > "$dir/otp"
head -n 10 "$dir/otp" > "$dir/otp.raw"
expected raw | cmp - "$dir/otp.raw"

# The host reference and the native Unicode 17 adapter are test-only controls.
(cd "$dir" && erl -noshell -eval '
    {ok, Raw} = file:read_file("otp.raw"),
    ok = file:write_file("otp.nfc", unicode:characters_to_nfc_binary(Raw)),
    halt().')
lab="$dir/explicit"
mkdir -p "$lab/src"
cp "$fixture"/{cases,lab}.aivl examples/qwen/src/{nfc,nfc_data}.aivl "$lab/src/"
echo 'entry = "lab"' > "$lab/aiv.toml"
"$kit" form modules/lab --project "$lab" exports=main imports=aiv/console,aiv/machine,cases,nfc calls=any grants=Machine,Print
"$kit" form modules/cases --project "$lab" exports=rows imports=aiv/json
cp examples/qwen/contracts/modules/{nfc,nfc_data}.aivf "$lab/contracts/modules/"
"$kit" build "$lab" "${flags[@]}"
run_arm "$lab/build/lab.elf" > "$dir/arm.nfc"
expected nfc > "$dir/expected.nfc"
cmp "$dir/expected.nfc" "$dir/otp.nfc"
cmp "$dir/otp.nfc" "$dir/arm.nfc"
echo 'Explicit NFC matched all 10 expected rows. Two decomposed accents and one Hangul sequence changed.'
(cd "$dir" && shasum -a 256 otp.raw otp.nfc arm.nfc)
