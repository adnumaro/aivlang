#!/bin/sh
# Replay saved work exactly, including the submissions rejected by the parser.
set -eu
cd "$(dirname "$0")"
root=$(cd ../.. && pwd)
export AIVK="${AIVK:-$root/bin/aivk}"
export CARGO_TARGET_DIR="$root/target/cold"
shasum -a 256 -c oracle/frozen.sha256
shasum -a 256 -c answers.sha256
"${CARGO:-cargo}" test --locked --manifest-path oracle/Cargo.toml
"${CARGO:-cargo}" build --locked --manifest-path oracle/Cargo.toml
report=$(mktemp)
trap 'unlink "$report"' EXIT
for answer in authors/*.aivl; do
    name=${answer##*/}
    status=0
    "$CARGO_TARGET_DIR/debug/aiv_eval" "${name%%_*}" "$PWD/$answer" > "$report" || status=$?
    diff -u "${answer%.aivl}.json" "$report"
    if grep -q '"status":"pass"' "$report"; then test "$status" = 0; else test "$status" = 1; fi
    printf '%s ' "$name"
    cat "$report"
done
