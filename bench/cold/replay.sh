#!/bin/sh
# Compare two decisions with independent references over 28,561 and 7,488 inputs.
# The checker also refuses a changed decision and a program that does not compile.
set -eu
cd "$(dirname "$0")"
root=$(cd ../.. && pwd)
export AIVK="${AIVK:-$root/bin/aivk}"
export CARGO_TARGET_DIR="$root/target/cold"
"${CARGO:-cargo}" test --locked --manifest-path oracle/Cargo.toml -- --nocapture
