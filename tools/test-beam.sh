#!/bin/sh
# Scope generated code to one run of one Kit profile and one installed OTP.
# The selected fixtures prepend the launcher only to the Kit's own PATH.
set -eu
cache=$(mktemp -d)
trap 'rm -rf "$cache"' EXIT
"${CARGO:-cargo}" build --locked --profile test -p aiv-test-support --example test-escript \
    --message-format=json-render-diagnostics > "$cache/build.jsonl"
launcher=$(jq -r 'select(.reason == "compiler-artifact" and .target.name == "test-escript" and .executable) | .executable' "$cache/build.jsonl")
install -m 700 "$launcher" "$cache/escript"
command -v escript > "$cache/identity"
env -i PATH="$PATH" HOME="$HOME" ERL_CRASH_DUMP_SECONDS=0 erl +S 1:1 -noshell -eval '
    io:format("~s~n", [erlang:system_info(system_version)]),
    [begin
        {ok, Bytes} = file:read_file(filename:join([code:lib_dir(App), "include", Name])),
        io:format("~p~n", [crypto:hash(sha256, Bytes)])
    end || {App, Name} <- [{kernel, "file.hrl"}, {public_key, "public_key.hrl"}]],
    halt().' >> "$cache/identity"
status=0
AIV_TEST_BEAM_DIR="$cache" "$@" || status=$?
if [ -s "$cache/counts" ]; then
    sort "$cache/counts" | uniq -c
fi
exit "$status"
