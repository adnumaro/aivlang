#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
kit=${AIVK:-"$PWD/bin/native/aivk"}
case "$*" in
    ""|--stream|--build) ;;
    *) echo "Usage: bash bench/savia/frame/check.sh [--stream|--build]" >&2; exit 2 ;;
esac
out="$PWD/target/savia/frame"
mkdir -p "$out"
stage=$(mktemp -d "$out/build.XXXXXX")
trap 'rm -r "$stage"' EXIT

cp -R examples/savia/src "$stage/"
sed 's/^entry = "app"$/entry = "frame"/' examples/savia/aiv.toml > "$stage/aiv.toml"
cat >> "$stage/aiv.toml" <<'TOML'

[modules.frame]
imports = ["app", "domain", "ui", "aiv/machine", "paint", "font", "art"]
grants = ["Machine"]
exports = ["main"]

[modules.paint]
imports = ["aiv/machine"]
grants = ["Machine"]
exports = ["rgb", "box", "pill", "line"]

[modules.font]
imports = ["paint", "aiv/machine"]
grants = ["Machine"]
exports = ["label", "width", "center", "wrap"]

[modules.art]
imports = ["paint"]
grants = ["Machine"]
exports = ["valley", "leaf", "check", "star", "flag"]
TOML
cp bench/savia/frame/*.aivl "$stage/src/"
"$kit" build "$stage" --target aarch64-linux --freestanding >/dev/null
mv "$stage/build/frame.elf" "$out/"
echo 'Built target/savia/frame/frame.elf' >&2
if [[ ${1:-} == --build ]]; then exit 0; fi

run() {
    if [[ $(uname -sm) == 'Linux aarch64' ]]; then
        "$out/frame.elf" "$@"
    else
        docker run --rm --pull never -i --platform linux/arm64 --network none \
          --read-only --cpus=1 --cap-drop ALL --user 65534:65534 \
          --mount "type=bind,src=$out/frame.elf,dst=/entry,readonly" \
          --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819 "$@"
    fi
}

if [[ ${1:-} == --stream ]]; then
    run
    exit 0
fi
run --check > "$stage/replay"
printf '32 312\n336 215\n331 312\n377 312\n' | run > "$stage/stream"
cmp "$stage/replay" "$stage/stream"
frames=(initial toggle done priority star)
bytes=1507920
test "$(wc -c < "$stage/replay")" -eq "$((${#frames[@]} * bytes))"
for i in "${!frames[@]}"; do
    dd if="$stage/replay" of="$out/${frames[i]}.bgra" bs=$bytes skip="$i" count=1 2>/dev/null
done
echo 'Native checks passed. Frames in target/savia/frame/' >&2
