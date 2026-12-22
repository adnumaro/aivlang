#!/bin/bash
# Keep the behavioral oracle in Aiv. Only the ARM64 replay may need Docker.
set -euo pipefail
if [[ $# -gt 1 || ( $# -eq 1 && $1 != --js && $1 != --arm64 ) ]]; then
    echo "Usage: $0 [--js|--arm64]" >&2
    exit 2
fi
cd "$(dirname "$0")/../.."
mkdir -p target
stage=$(mktemp -d "$PWD/target/selector.XXXXXXXX")
trap 'rm -r "$stage"' EXIT
cp -R examples/selector/{aiv.toml,src} "$stage/"
bash packages/ui/install.sh "$stage" --components
bash packages/ui/install.sh "$stage" --components --check
cp bench/ui/selector/checks.aivl "$stage/src/"
entry=checks
if [[ ${1:-} != --js ]]; then
    entry=runner
    cp bench/ui/selector/runner.aivl "$stage/src/"
    cat >> "$stage/aiv.toml" <<'MANIFEST'

[modules.runner]
imports = ["checks", "aiv/console"]
exports = ["main"]
grants = ["Print"]
MANIFEST
fi
sed "s/^entry = \"selector\"$/entry = \"$entry\"/" "$stage/aiv.toml" > "$stage/checked"
mv "$stage/checked" "$stage/aiv.toml"
cat >> "$stage/aiv.toml" <<'MANIFEST'

[modules.checks]
imports = ["selector", "state", "ui"]
exports = ["main"]
MANIFEST
case ${1:-} in
    --js)
        "${AIVK:-$PWD/bin/javascript/aivk}" build "$stage" --target javascript
        actual=$(cd "$stage/build/js" && node --input-type=module -e 'import {main} from "./checks.mjs"; console.log(main())')
        ;;
    --arm64)
        "${AIVK:-$PWD/bin/native/aivk}" build "$stage" --target aarch64-linux --freestanding
        if [[ $(uname -sm) == 'Linux aarch64' ]]; then
            actual=$("$stage/build/runner.elf")
        else
            actual=$(docker run --rm --pull never --platform linux/arm64 --network none \
                --read-only --cpus=1 --cap-drop ALL --user 65534:65534 \
                --mount "type=bind,src=$stage/build/runner.elf,dst=/entry,readonly" \
                --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819)
        fi
        ;;
    *) actual=$("${AIVK:-$PWD/bin/aivk}" run "$stage") ;;
esac
printf '%s\n' "$actual"
test "$actual" = selector-ok
