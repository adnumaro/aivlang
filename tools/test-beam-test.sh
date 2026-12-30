#!/bin/sh
# Run under tools/test-beam.sh. Use real OTP, compare outputs from fresh
# directories and make sure a broken input can never hit a previous build.
set -eu
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export PATH="$AIV_TEST_BEAM_DIR:$PATH" ERL_FLAGS="+S 1:1 +A 1"
for attempt in first second; do
    mkdir "$work/$attempt"
    cp runtime/beam/compile.escript runtime/beam/package.escript "$work/$attempt"
    (
        cd "$work/$attempt"
        cat > aiv_entry.erl <<'ERL'
-module(aiv_entry).
-include_lib("kernel/include/file.hrl").
-export([main/1]).
main(_) -> io:put_chars("ready").
ERL
        escript compile.escript aiv_entry.erl
        escript package.escript
        actual=$(escript program.escript)
        test "$actual" = ready
    )
done
for output in aiv_entry.beam program.escript; do
    cmp "$work/first/$output" "$work/second/$output"
done
for stage in compile package; do
    for result in built reused; do
        test "$(grep -Fxc "$stage.escript $result" "$AIV_TEST_BEAM_DIR/counts")" = 1
    done
done
mkdir "$work/invalid"
cp runtime/beam/compile.escript runtime/beam/package.escript "$work/invalid"
cd "$work/invalid"
echo 'invalid.' > aiv_entry.erl
for attempt in first second; do
    if escript compile.escript aiv_entry.erl >"$work/error" 2>&1; then exit 1; fi
    grep -q aiv_entry.erl "$work/error"
    test ! -f aiv_entry.beam
    test "$(wc -l < "$AIV_TEST_BEAM_DIR/counts")" -eq 4
done
