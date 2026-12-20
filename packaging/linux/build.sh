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
if command -v mix || command -v cargo; then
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
erl -noshell -eval '{ok, _} = application:ensure_all_started(postgrex), halt().'

cp -R /opt/aiv/examples/equations .
aivk single --check --json < equations/src/main.aivl | grep '"edition":4'
test "$(aivk run equations)" = 'Hello, Aiv!'
aivc build inventory.step /opt/aiv/examples/transfer -o inventory
check_elf ./inventory
test "$(echo '10 0 0 9 2 1 4 9' | ./inventory)" = '6 4 0 10 9 0'
CHECK
echo "Verified $image with OTP, edition 4 and a native inventory transition."
if [ "${2:-}" = --service ]; then
    packaging/linux/service-smoke.sh "$image"
fi
