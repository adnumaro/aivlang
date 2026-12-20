#!/bin/bash
# This opt-in test only needs Docker on a non-Linux/ARM64 host.
set -euo pipefail
cd "$(dirname "$0")/../../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
case "$*" in
    ""|--interactive|--build) ;;
    *) echo "Usage: bash bench/savia/native/run.sh [--interactive|--build]" >&2; exit 2 ;;
esac
out="$PWD/target/savia"
mkdir -p "$out"
stage=$(mktemp -d "$out/terminal.XXXXXX")
trap 'rm -r "$stage"' EXIT

# Retain the application's own checks. Only the terminal adapter gets effects.
cp -R examples/savia/src "$stage/"
sed 's/^entry = "app"$/entry = "terminal"/' examples/savia/aiv.toml > "$stage/aiv.toml"
cat >> "$stage/aiv.toml" <<'TOML'

[modules.terminal]
imports = ["app", "domain", "ui", "aiv/console", "aiv/machine"]
grants = ["Machine", "Print"]
exports = ["main"]
TOML
cp bench/savia/native/terminal.aivl "$stage/src/"
"$kit" build "$stage" --target aarch64-linux --freestanding > /dev/null
mv "$stage/build/terminal.elf" "$out/"
echo "Built target/savia/terminal.elf" >&2
if [[ ${1:-} == --build ]]; then exit 0; fi

run() {
    if [[ $(uname -sm) == 'Linux aarch64' ]]; then
        "$out/terminal.elf" "$@"
    else
        docker run --rm --pull never -i --platform linux/arm64 --network none \
          --read-only --cpus=1 --cap-drop ALL --user 65534:65534 \
          --mount "type=bind,src=$out/terminal.elf,dst=/entry,readonly" \
          --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 "$@"
    fi
}

if [[ ${1:-} == --interactive ]]; then
    run --interactive
else
    run | tee "$out/terminal.txt"
fi
