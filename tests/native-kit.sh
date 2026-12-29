#!/bin/sh
# Run after just console-kit native-kit. Use only the public Machine example.
set -eu
umask 077
cd "$(dirname "$0")/.."
mkdir -p target
work=$(mktemp -d "$PWD/target/native-kit.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
project="$work/machine example"
dest="$work/selected kit"
mkdir "$project"
cp -R examples/arm64/aiv.toml examples/arm64/contracts examples/arm64/src "$project/"
sh packaging/kit.sh "$project" "$dest" >"$work/result"
kit="$dest/bin/aivk"
cmp bin/native/aivk "$kit"
cmp compiler/LICENCE "$dest/notices/core/LICENCE"
cmp runtime/native/UNICODE-LICENSE.txt "$dest/notices/native/UNICODE-LICENSE.txt"
test -z "$(find "$dest/bin" ! -path "$dest/bin" ! -path "$kit" -print)"
grep -Fq '"required":[]' "$work/result"
grep -Fq '"installed":[]' "$work/result"
mkdir "$work/empty"
PATH="$work/empty" "$kit" prepare "$project" --plan >"$work/plan"
grep -Fq '"kit":"native"' "$work/plan"
PATH="$work/empty" "$kit" build "$project" --target aarch64-linux --freestanding
test -s "$project/build/main.elf"
test ! -e "$project/build/main.escript"
echo 'The selected native Kit built the Machine example without external tools.'
