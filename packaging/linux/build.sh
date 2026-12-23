#!/bin/sh
# Build one local image. The database integration check is opt-in.
set -eu
case "$#:${1:-}:${2:-}" in
    1:arm64:|1:amd64:|2:arm64:--service|2:amd64:--service) ;;
    *) echo 'Usage: packaging/linux/build.sh arm64|amd64 [--service]' >&2; exit 64 ;;
esac
cd "$(dirname "$0")/../.."
version=$(sed -n '/^\[workspace.package\]$/,/^$/s/^version = "\([^"]*\)"/\1/p' Cargo.toml)
test -n "$version"
image="aiv:$version-linux-$1"
platform="linux/$1"
docker buildx build --platform "$platform" --load -t "$image" -f packaging/linux/Dockerfile .
test "$(docker image inspect --format '{{.Os}}/{{.Architecture}}' "$image")" = "$platform"

offline() { docker run --pull never --rm --platform "$platform" --network none "$@"; }
test "$(offline "$image" --version)" = "aivk $version"
offline -i --entrypoint sh "$image" -es -- "$1" "$version" <<'CHECK'
test "$(id -u)" -ne 0
test "$(dpkg --print-architecture)" = "$1"
test "$(aivc --version)" = "aivc $2"
if command -v mix || command -v cargo || command -v gleam || command -v elixir; then
    echo 'Unexpected build tool in the runtime image.' >&2
    exit 1
fi

case "$1" in
    arm64) machine='AArch64' ;;
    amd64) machine='Advanced Micro Devices X86-64' ;;
esac
check_elf() {
    readelf -h "$1" | grep -E "Machine: +$machine$"
}
check_elf "$(command -v aivk)"
check_elf "$(command -v aivc)"
test ! -e /usr/local/bin/aiv-libs
erl -noshell -eval '
    false = os:getenv("ERL_LIBS"),
    {error,bad_name} = code:lib_dir(postgrex),
    {error,bad_name} = code:lib_dir(elixir),
    halt().'
aivk new workshop --web
aivk prepare workshop >report
grep -Fq '"required":[]' report
grep -Fq '"installed":[]' report
AIV_PRIVATE_TERMS=none aivk bundle workshop --out service
test "$(escript service/app.escript --check)" = OK

cp -R /opt/aiv/examples/equations .
aivk single --check --json < equations/src/main.aivl | grep '"edition":4'
test "$(aivk run equations)" = 'Hello, Aiv!'
# Exercise the exact same program under every advisory decision with networking
# disabled. The operator's copy stays strict. Only this test copy can change.
cp -R /opt/aiv/examples/external .
if aivk check external --json > report 2> diagnosis; then
    echo 'Strict external check accepted missing Hex metadata.' >&2
    exit 1
fi
test ! -s report
grep -q '"code":"X103"' diagnosis
for policy in warn skip; do
    case "$policy" in
        warn) expected=unknown ;;
        skip) expected=skipped ;;
    esac
    sed "s/^policy = \"strict\"$/policy = \"$policy\"/" /opt/aiv/examples/external/aiv.toml > external/aiv.toml
    aivk inspect external --json > report 2> diagnosis
    test "$(grep -c '^WARNING ' diagnosis)" -eq 2
    test "$(grep -o "\"status\":\"$expected\"" report | wc -l)" -eq 2
    test "$(aivk run external 2> diagnosis)" = 'STRASSE 0.3 cba'
    test "$(grep -c '^WARNING ' diagnosis)" -eq 2
done
grep -q '^policy = "strict"$' /opt/aiv/examples/external/aiv.toml
echo 'External release policies passed without network access.'
aivc build inventory.step /opt/aiv/examples/transfer -o inventory
check_elf ./inventory
test "$(echo '10 0 0 9 2 1 4 9' | ./inventory)" = '6 4 0 10 9 0'
CHECK
echo "Verified $image with OTP, edition 4 and a native inventory transition."
if [ "${2:-}" = --service ]; then
    packaging/linux/service-smoke.sh "$image"
fi
