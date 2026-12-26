#!/bin/bash
# Explicit Linux execution check. No Docker or OTP in the target executable.
set -euo pipefail
cd "$(dirname "$0")/../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
mkdir -p target
stage=$(mktemp -d "$PWD/target/aiv-arm64.XXXXXX")
trap 'rm -r "$stage"' EXIT
cp -R examples/arm64/{src,contracts,aiv.toml} "$stage/"
compile() {
    "$kit" build "$stage" --target aarch64-linux --freestanding
}
run_elf() {
    if [[ $(uname -sm) == 'Linux aarch64' ]]; then
        "$stage/build/main.elf"
    else
        docker run --rm --platform linux/arm64 --network none --read-only --cpus=1 \
            --mount "type=bind,src=$stage/build/main.elf,dst=/entry,readonly" \
            --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
    fi
}
compile
test "$(run_elf)" = 'Hello from Aiv on Linux ARM64'
# Nobody reads the output. The signal ends the program, or the failed write does if the
# parent ignores the signal. Both are the status 141.
unread() {
    local script='for how in - ""; do (trap "$how" PIPE; { sleep 0.2; "$0"; echo "$?" >&2; } | true); done'
    if [[ $(uname -sm) == 'Linux aarch64' ]]; then
        bash -c "$script" "$stage/build/main.elf" 2>&1
    else
        docker run --rm --pull=never --platform linux/arm64 --network none --read-only --cpus=1 \
            --mount "type=bind,src=$stage/build/main.elf,dst=/entry,readonly" --entrypoint /bin/bash \
            rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 -c "$script" /entry 2>&1
    fi
}
test "$(unread)" = "$(printf '%s\n' 141 141)"
"$kit" form modules/main --project "$stage" imports+=aiv/json
for test_case in codec native; do
    cp "tools/cli/tests/fixtures/arm64/$test_case.aivl" "$stage/src/main.aivl"
    compile
    actual=$(run_elf)
    echo "$actual"
    test "$actual" = "$test_case-ok"
done
# A decimal slot prints as it does on OTP.
"$kit" form modules/main --project "$stage" imports-=aiv/json
cp tools/cli/tests/fixtures/arm64/decimal.aivl "$stage/src/main.aivl"
compile
test "$(run_elf)" = "$(printf '%s\n' '0 and 42' '[-9223372036854775808]' '[9223372036854775807]' '500000!')"
# The functions that go through a list give what they give on OTP and in a client. One of the
# lists has 200,000 elements, which is too long for the stack of a recursion.
{ echo 'main!Print = print(answers)'; cat tools/cli/tests/fixtures/lists.aivl; } >"$stage/src/main.aivl"
compile
test "$(run_elf)" = "$(cat tools/cli/tests/fixtures/lists.txt)"
echo 'Lists passed.'
"$kit" form modules/main --project "$stage" imports+=aiv/json
cp tools/cli/tests/fixtures/arm64/prefix_bounds.aivl "$stage/src/main.aivl"
compile
test "$(run_elf)" = bounds-ok
cp tools/cli/tests/fixtures/arm64/prefix_exhaust.aivl "$stage/src/main.aivl"
compile
status=0
run_elf >"$stage/exhausted" || status=$?
test "$status" = 120
test ! -s "$stage/exhausted"
echo 'Prefix bounds and arena exhaustion passed.'
# A value without parameters is computed once. At each use it would fill the memory.
"$kit" form modules/main --project "$stage" imports-=aiv/json imports+=aiv/list,aiv/text grants-=Machine
cp tools/cli/tests/fixtures/arm64/kept.aivl "$stage/src/main.aivl"
compile
test "$(run_elf)" = "$(printf '%s\n' 20000 1001 'found Axxx' 'found Axxx' 'kept Axxx')"
echo 'Values are computed once.'
# Two that need each other end the program with the same sentence as on OTP.
cp examples/arm64/contracts/modules/main.aivf "$stage/contracts/modules/"
"$kit" form modules/main --project "$stage" grants-=Machine
printf '%s\n' 'main!Print = print(tide)' 'tide = pick(9)' 'pick n =' '  n > 5 -> moon' '  _ -> "x"' 'moon = tide <> "!"' > "$stage/src/main.aivl"
compile
status=0
said=$(run_elf 2>&1) || status=$?
test "$status $said" = '117 tide needs moon, and moon needs tide, so neither can be computed. Remove one of these uses.'
cp examples/arm64/contracts/modules/main.aivf "$stage/contracts/modules/"
for expression in '9223372036854775807+1' '9223372036854775807*2' '(0-9223372036854775807-1)/(0-1)' '(0-9223372036854775807-1) - 1'; do
    printf 'main = %s\n' "$expression" >"$stage/src/main.aivl"
    compile
    status=0
    run_elf || status=$?
    test "$status" = 123
done
echo 'ARM64 checks passed, including overflow exits.'
