#!/bin/sh
# Run after just build and just console-kit with cached crates and local OTP.
set -eu
umask 077
cd "$(dirname "$0")/.."
root=$PWD
if [ ! -x bin/aivk ] || [ ! -x bin/console/aivk ]; then
    echo 'Run just build and just console-kit first.' >&2
    exit 1
fi

work=$(cd "${TMPDIR:-/tmp}" && mktemp -d "$PWD/aiv-workspace.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM

kit_tree() {
    CARGO_TERM_COLOR=never "${CARGO:-cargo}" tree -p aivlang --locked --offline \
        --edges normal,build --prefix none --format '{p}' "$@"
}
kit_tree >"$work/server.tree"
kit_tree --no-default-features >"$work/console.tree"
kit_tree --no-default-features --features native >"$work/native.tree"
kit_tree --no-default-features --features javascript >"$work/javascript.tree"
grep -q '^aiv-javascript ' "$work/javascript.tree"
if grep -q '^aiv-javascript ' "$work/console.tree" "$work/server.tree" "$work/native.tree"; then
    echo 'Only the JavaScript Kit should link the JavaScript backend.' >&2
    exit 1
fi
grep -q '^aivlang ' "$work/console.tree"
grep -q '^aiv-native ' "$work/native.tree"
if grep -q '^aiv-native ' "$work/console.tree" "$work/server.tree" "$work/javascript.tree"; then
    echo 'Only the native Kit should link the AArch64 backend.' >&2
    exit 1
fi
for package in postgres rustls ctrlc aws-lc-rs aiv-postgres aiv-server aiv-http; do
    if grep -q "^$package " "$work/console.tree" "$work/native.tree" "$work/javascript.tree"; then
        echo "Unexpected dependency outside the server Kit: $package" >&2
        exit 1
    fi
    if ! grep -q "^$package " "$work/server.tree"; then
        echo "Missing dependency in the server Kit: $package" >&2
        exit 1
    fi
done

# A console installation never needs the server build. A fresh destination
# gets a single binary and notices, even on a full build host.
fresh="$work/selected kit"
CARGO=false sh packaging/kit.sh examples/hello "$fresh" >"$work/installed"
cmp "$root/bin/console/aivk" "$fresh/bin/aivk"
test -f "$fresh/notices/core/LICENCE"
test ! -e "$fresh/notices/native"
test -z "$(find "$fresh/bin" ! -path "$fresh/bin" ! -path "$fresh/bin/aivk" -print)"
if CARGO=false sh packaging/kit.sh examples/hello "$fresh" >/dev/null 2>&1; then
    echo 'An existing Kit was overwritten.' >&2
    exit 1
fi

# Copy only the executables and project sources. No sibling libraries, build
# products or development checkout should be needed to run either binary.
cd "$work"
unset ERL_LIBS ERL_AFLAGS ERL_ZFLAGS AIV_TRACE
export ERL_FLAGS="+S 1:1 +A 1 -no_dot_erlang" ERL_CRASH_DUMP_SECONDS=0
mkdir console server empty
cp "$root/bin/aivk" server/
cp "$root/bin/console/aivk" console/
for name in hello worker tasks entities; do
    mkdir "$name"
    cp "$root/examples/$name/aiv.toml" "$name/"
    cp -R "$root/examples/$name/src" "$name/"
done
cp -R "$root/examples/entities/infra" entities/
printf '%s\n' '{"page":1}' '{"page":0}' >worker.input
for profile in console server; do
    kit="$PWD/$profile/aivk"
    "$kit" run hello >"$profile.hello"
    "$kit" run worker <worker.input >"$profile.worker"
    for name in hello tasks entities; do
        PATH="$PWD/empty" "$kit" prepare "$name" --plan >"$profile.$name.plan"
    done
done
printf '%s\n' 'Hello, Aiv!' >hello.expected
diff -u hello.expected console.hello
diff -u server.hello console.hello
diff -u server.worker console.worker
for name in hello tasks entities; do
    diff -u "server.$name.plan" "console.$name.plan"
done

# Infrastructure without a BEAM driver still requires the server Kit.
# An empty tool path prevents downloading anything if a guard regresses.
PATH="$PWD/empty" ./server/aivk prepare entities >prepared
if PATH="$PWD/empty" ./console/aivk prepare tasks >out 2>issue; then
    echo 'The console Kit unexpectedly prepared a PostgreSQL service.' >&2
    exit 1
fi
test ! -s out
for profile in console server; do
    test -z "$(find "$profile" ! -path "$profile" ! -path "$profile/aivk" -print)"
done

erl -noshell -eval '
    Read = fun(Path) -> {ok, Bytes} = file:read_file(Path), json:decode(Bytes) end,
    Plan = fun(Name, Kit, Required) ->
        #{<<"ok">> := true, <<"plan">> := true, <<"kit">> := Kit,
          <<"required">> := Required, <<"installed">> := []} = Read("console." ++ Name ++ ".plan")
    end,
    Plan("hello", <<"console">>, []),
    Plan("tasks", <<"server">>, [<<"postgres">>]),
    Plan("entities", <<"server">>, []),
    #{<<"ok">> := true, <<"required">> := [], <<"installed">> := []} = Read("installed"),
    #{<<"ok">> := true, <<"installed">> := []} = Read("prepared"),
    #{<<"code">> := <<"X107">>, <<"message">> := Message} = Read("issue"),
    {_, _} = binary:match(Message, <<"server">>),
    {ok, Worker} = file:read_file("console.worker"),
    [_, _] = [json:decode(Line) || Line <- binary:split(Worker, <<"\n">>, [global, trim])],
    halt().'
echo 'All four dependency graphs passed. Console and server execution and preparation checks passed.'
