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
grep -q '^aivlang ' "$work/console.tree"
for package in postgres rustls ctrlc aws-lc-rs aiv-postgres aiv-server aiv-http; do
    if grep -q "^$package " "$work/console.tree"; then
        echo "Unexpected dependency in the console Kit: $package" >&2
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
# The console Kit writes the complete starter without any external tool.
# No compiler checkout, package tool or network installer is on PATH.
PATH="$PWD/empty" console/aivk new editor --ui >created
cmp "$root/examples/editor/aiv.toml" editor/aiv.toml
diff -r "$root/examples/editor/src" editor/src
test ! -e editor/src/ui.aivl
cp -R "$root/examples/entities/infra" entities/
printf '%s\n' '{"page":1}' '{"page":0}' >worker.input
for profile in console server; do
    kit="$PWD/$profile/aivk"
    "$kit" run hello >"$profile.hello"
    "$kit" run worker <worker.input >"$profile.worker"
    for name in hello tasks editor entities; do
        PATH="$PWD/empty" "$kit" prepare "$name" --plan >"$profile.$name.plan"
    done
done
printf '%s\n' 'Hello, Aiv!' >hello.expected
diff -u hello.expected console.hello
diff -u server.hello console.hello
diff -u server.worker console.worker
for name in hello tasks editor entities; do
    diff -u "server.$name.plan" "console.$name.plan"
done

# Infrastructure without a BEAM driver still requires the server Kit.
# An empty tool path prevents downloading anything if a guard regresses.
PATH="$PWD/empty" ./server/aivk prepare entities >prepared
PATH="$PWD/empty" ./server/aivk prepare editor >editor.prepared
diff -u prepared editor.prepared
for service in tasks editor; do
    if PATH="$PWD/empty" ./console/aivk prepare "$service" >out 2>"$service.issue"; then
        echo 'The console Kit unexpectedly prepared a PostgreSQL service.' >&2
        exit 1
    fi
    test ! -s out
done
for profile in console server; do
    test -z "$(find "$profile" ! -path "$profile" ! -path "$profile/aivk" -print)"
done

# The embedded service packages only Aiv BEAMs. A bogus builder driver must
# neither be selected nor change startup after relocating the executable.
mkdir -p unused/postgrex/ebin
printf 'invalid\n' >unused/postgrex/ebin/postgrex.app
ERL_LIBS="$PWD/unused" ./server/aivk bundle editor --out page
mv page/app.escript empty/
test "$(cd empty && escript app.escript --check)" = OK

erl -noshell -eval '
    Read = fun(Path) -> {ok, Bytes} = file:read_file(Path), json:decode(Bytes) end,
    Plan = fun(Name, Kit, Required) ->
        #{<<"ok">> := true, <<"plan">> := true, <<"kit">> := Kit,
          <<"required">> := Required, <<"installed">> := []} = Read("console." ++ Name ++ ".plan")
    end,
    Plan("hello", <<"console">>, []),
    Plan("tasks", <<"server">>, [<<"postgres">>]),
    Plan("editor", <<"server">>, []),
    Plan("entities", <<"server">>, []),
    #{<<"ok">> := true, <<"required">> := [], <<"installed">> := []} = Read("installed"),
    #{<<"ok">> := true, <<"installed">> := []} = Read("prepared"),
    lists:foreach(fun(Service) ->
        #{<<"code">> := <<"X107">>, <<"message">> := Message} = Read(Service ++ ".issue"),
        {_, _} = binary:match(Message, <<"server">>)
    end, ["tasks","editor"]),
    {ok, Sections} = escript:extract("empty/app.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    true = lists:keymember("aiv_entry.beam", 1, Files),
    true = lists:keymember("aiv_bundle.beam", 1, Files),
    lists:foreach(fun({Name,Bin}) ->
        ".beam" = filename:extension(Name),
        true = lists:prefix("aiv", Name),
        {ok, {_, [{imports, Imports}]}} = beam_lib:chunks(Bin, [imports]),
        [] = [M || {M,_,_} <- Imports, M =:= elixir orelse M =:= postgrex
              orelse lists:prefix("Elixir.", atom_to_list(M))]
    end, Files),
    {ok, Worker} = file:read_file("console.worker"),
    [_, _] = [json:decode(Line) || Line <- binary:split(Worker, <<"\n">>, [global, trim])],
    halt().'
echo 'Both Kit profiles and the standalone editor bundle passed.'
