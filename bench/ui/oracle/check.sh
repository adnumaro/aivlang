#!/bin/bash
# Keep the behavioral oracle in Aiv. The default check is offline JavaScript.
# --arm64 uses the local Docker socket on hosts other than Linux ARM64.
set -euo pipefail
if [[ $# -gt 1 || ( $# -eq 1 && $1 != --js && $1 != --arm64 && $1 != --otp ) ]]; then
    echo "Usage: $0 [--js|--arm64|--otp]" >&2
    exit 2
fi
cd "$(dirname "$0")/../../.."
mkdir -p target
stage=$(mktemp -d "$PWD/target/ui-check.XXXXXXXX")
trap 'rm -r "$stage"' EXIT
mkdir "$stage/src"
cp bench/ui/oracle/checks.aivl "$stage/src/"
if [[ ${1:-} == --arm64 || ${1:-} == --otp ]]; then
    cp bench/ui/oracle/runner.aivl "$stage/src/"
    sed 's/^entry = "checks"/entry = "runner"/' bench/ui/oracle/aiv.toml > "$stage/aiv.toml"
    cat >> "$stage/aiv.toml" <<'MANIFEST'

[modules.runner]
imports = ["checks", "aiv/console"]
exports = ["main"]
grants = ["Print"]
MANIFEST
else
    cp bench/ui/oracle/aiv.toml "$stage/"
fi
bash packages/ui/install.sh "$stage"
if [[ ${1:-} == --otp ]]; then
    actual=$("${AIVK:-$PWD/bin/aivk}" run "$stage")
elif [[ ${1:-} == --arm64 ]]; then
    "${AIVK:-$PWD/bin/native/aivk}" build "$stage" --target aarch64-linux --freestanding
    if [[ $(uname -sm) == 'Linux aarch64' ]]; then
        actual=$("$stage/build/runner.elf")
    else
        actual=$(docker run --rm --pull=never --platform linux/arm64 --network none --read-only --cpus=1 --cap-drop ALL --user 65534:65534 \
            --mount "type=bind,src=$stage/build/runner.elf,dst=/entry,readonly" \
            --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819)
    fi
else
    "${AIVK:-$PWD/bin/javascript/aivk}" build "$stage" --target javascript
    actual=$(cd "$stage/build/js" && node --input-type=module -e 'import {main} from "./checks.mjs"; console.log(main())')
fi
printf '%s\n' "$actual"
test "$actual" = ui-ok
