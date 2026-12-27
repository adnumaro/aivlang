#!/bin/sh
# Keep the checkout read-only. Only remove the directory this run created.
set -eu
unset CDPATH
cd "$(dirname "$0")"
repo=$(cd ../.. && pwd -P)
kit="$repo/bin/aivk"
gleam=$(command -v gleam || printf '%s' "$repo/.tools/bin/gleam")
case "$gleam" in /*) ;; *) gleam="$PWD/$gleam" ;; esac
test -x "$kit" || { echo "Run just build first." >&2; exit 1; }
test -x "$gleam" || { echo "Install the stock Gleam compiler first." >&2; exit 1; }

parent=$(cd "${TMPDIR:-/tmp}" && pwd -P)
case "$parent/" in "$repo"/*) parent=/tmp ;; esac
trial=$(mktemp -d "$parent/aiv-vote-host.XXXXXXXX")
trap 'rm -rf -- "$trial"' 0
trap 'exit 1' HUP INT TERM
cp -R gleam.toml src pair.escript "$trial/"
cd "$trial"
unset AIV_TRACE AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_TEST_DATABASE_URL AIV_IDENTITY_FILE AIV_EDITORIAL_KEY
export TMPDIR="$trial" RAYON_NUM_THREADS=1 GLEAM_OFFLINE=1
export ERL_FLAGS="+S 1:1 +A 1 +SDcpu 1 +SDio 1" ERL_CRASH_DUMP_SECONDS=0

"$kit" --version >&2
"$gleam" --version >&2
escript pair.escript prepare "$trial" "$repo/examples/review/product.toml" "$kit" "$gleam"
"$gleam" build --target erlang --warnings-as-errors >&2
for p in plain title content both
do
    root="$trial/$p"
    preview=$("$kit" derive "$root/product.toml")
    revision=${preview##*'"revision":"'}
    revision=${revision%%'"'*}
    test "${#revision}" = 64
    "$kit" derive "$root/product.toml" --revision "$revision" --output "$root/service" > "$root/recipe.json"
    "$kit" build "$root/service" > /dev/null
done

escript pair.escript link "$trial"
for p in plain title content both
do
    root="$trial/$p"
    escript pair.escript sample "$root/service/build/document.escript" > "$root/aiv.json"
    escript pair.escript sample "$root/stock.escript" > "$root/stock.json"
done
escript pair.escript sample "$trial/plain/mutant.escript" > "$trial/plain/mutant.json"
escript pair.escript report "$trial" "$kit" "$gleam"
