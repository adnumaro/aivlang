#!/bin/bash
# All behavior checks in checks.aivl. --js only invokes its generated main.
# --arm64 uses an existing local image and Docker's daemon socket outside Linux ARM64.
set -euo pipefail
if [[ $# -gt 1 || ( $# -eq 1 && $1 != --js && $1 != --arm64 ) ]]; then
    echo "Usage: $0 [--js|--arm64]" >&2
    exit 2
fi
cd "$(dirname "$0")/../../.."
mkdir -p target
stage=$(mktemp -d "$PWD/target/savia-check.XXXXXX")
trap 'rm -r "$stage"' EXIT
mkdir "$stage/src"
cp bench/savia/oracle/checks.aivl examples/savia/src/{domain,logic,screen,ui,app}.aivl "$stage/src/"
if [[ ${1:-} == --js ]]; then
    cp bench/savia/oracle/aiv.toml "$stage/"
    "${AIVK:-$PWD/bin/javascript/aivk}" build "$stage" --target javascript
    actual=$(cd "$stage/build/js" && node --input-type=module -e 'import {main} from "./checks.mjs"; console.log(main())')
else
    cp bench/savia/oracle/runner.aivl "$stage/src/"
    sed 's/^entry = "checks"/entry = "runner"/' bench/savia/oracle/aiv.toml > "$stage/aiv.toml"
    cat >> "$stage/aiv.toml" <<'MANIFEST'

[modules.runner]
imports = ["checks", "aiv/console"]
exports = ["main"]
grants = ["Print"]
MANIFEST
    if [[ ${1:-} == --arm64 ]]; then
        "${AIVK:-$PWD/bin/native/aivk}" build "$stage" --target aarch64-linux --freestanding
        if [[ $(uname -sm) == 'Linux aarch64' ]]; then
            actual=$("$stage/build/runner.elf")
        else
            actual=$(docker run --rm --pull=never --platform linux/arm64 --network none --read-only --cpus=1 \
                --mount "type=bind,src=$stage/build/runner.elf,dst=/entry,readonly" \
                --entrypoint /entry rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819)
        fi
    else
        actual=$("${AIVK:-$PWD/bin/aivk}" run "$stage")
    fi
fi
printf '%s\n' "$actual"
test "$actual" = savia-ok
