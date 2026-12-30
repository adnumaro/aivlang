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

# The Linux build resolves the workspace before selecting a Kit. The fixture
# sources stay outside the build context, but Cargo must see their manifest.
if ! grep -Fxq '!tools/cli/tests/support/Cargo.toml' packaging/linux/Dockerfile.dockerignore; then
    echo 'The Linux build context needs the aiv-test-support manifest.' >&2
    exit 1
fi

kit_tree() {
    CARGO_TERM_COLOR=never "${CARGO:-cargo}" tree -p aivlang --locked --offline \
        --edges normal,build --prefix none --format '{p}' "$@"
}
kit_tree >"$work/server.tree"
kit_tree --no-default-features >"$work/console.tree"
kit_tree --no-default-features --features native >"$work/native.tree"
kit_tree --no-default-features --features javascript >"$work/javascript.tree"
if grep -q '^aiv-test-support ' "$work"/*.tree; then
    echo 'Kit builds must not link integration fixtures.' >&2
    exit 1
fi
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
for name in hello worker tasks booking privacy documents entities; do
    mkdir "$name"
    cp "$root/examples/$name/aiv.toml" "$name/"
    cp -R "$root/examples/$name/src" "$name/"
    if [ -d "$root/examples/$name/contracts" ]; then cp -R "$root/examples/$name/contracts" "$name/"; fi
done
# The console Kit writes the complete starter without any external tool.
# No compiler checkout, package tool or network installer is on PATH.
PATH="$PWD/empty" console/aivk new records --records >created
cmp "$root/examples/records/aiv.toml" records/aiv.toml
diff -r "$root/examples/records/src" records/src
diff -r "$root/examples/records/contracts" records/contracts
cp -R "$root/examples/entities/infra" entities/
printf '%s\n' '{"page":1}' '{"page":0}' >worker.input
services="tasks records booking privacy documents"
for profile in console server; do
    kit="$PWD/$profile/aivk"
    "$kit" run hello >"$profile.hello"
    "$kit" run worker <worker.input >"$profile.worker"
    for name in hello entities $services; do
        PATH="$PWD/empty" "$kit" prepare "$name" --plan >"$profile.$name.plan"
    done
done
printf '%s\n' 'Hello, Aiv!' >hello.expected
diff -u hello.expected console.hello
diff -u server.hello console.hello
diff -u server.worker console.worker
for name in hello entities $services; do
    diff -u "server.$name.plan" "console.$name.plan"
done

# All database profiles still require the server Kit.
# An empty tool path prevents downloading anything if a guard regresses.
PATH="$PWD/empty" ./server/aivk prepare entities >prepared
for service in $services; do
    PATH="$PWD/empty" ./server/aivk prepare "$service" >"$service.prepared"
    diff -u prepared "$service.prepared"
    if PATH="$PWD/empty" ./console/aivk prepare "$service" >out 2>"$service.issue"; then
        echo 'The console Kit unexpectedly prepared a PostgreSQL service.' >&2
        exit 1
    fi
    test ! -s out
done
for profile in console server; do
    test -z "$(find "$profile" ! -path "$profile" ! -path "$profile/aivk" -print)"
done

# No service may package a stale library or load one after relocation.
mkdir -p unused/postgrex/ebin
printf 'invalid\n' >unused/postgrex/ebin/postgrex.app
for service in $services; do
    ERL_LIBS="$PWD/unused" AIV_PRIVATE_TERMS=none ./server/aivk bundle "$service" --out "$service.bundle"
    mkdir "empty/$service"
    mv "$service.bundle/app.escript" "empty/$service/"
    test "$(cd "empty/$service" && escript app.escript --check)" = OK
done

erl -noshell -eval '
    Read = fun(Path) -> {ok, Bytes} = file:read_file(Path), json:decode(Bytes) end,
    Plan = fun(Name, Kit) ->
        #{<<"ok">> := true, <<"plan">> := true, <<"kit">> := Kit,
          <<"required">> := [], <<"installed">> := []} = Read("console." ++ Name ++ ".plan")
    end,
    Plan("hello", <<"console">>),
    Plan("entities", <<"server">>),
    #{<<"ok">> := true, <<"required">> := [], <<"installed">> := []} = Read("installed"),
    #{<<"ok">> := true, <<"required">> := [], <<"installed">> := []} = Read("prepared"),
    Otp = code:root_dir() ++ "/",
    lists:foreach(fun(Service) ->
        Plan(Service, <<"server">>),
        #{<<"code">> := <<"X107">>, <<"message">> := Message} = Read(Service ++ ".issue"),
        {_, _} = binary:match(Message, <<"server">>),
        {ok, Sections} = escript:extract("empty/" ++ Service ++ "/app.escript", []),
        {archive, Archive} = lists:keyfind(archive, 1, Sections),
        {ok, Files} = zip:extract(Archive, [memory]),
        true = lists:keymember("aiv_entry.beam", 1, Files),
        true = lists:keymember("aiv_bundle.beam", 1, Files),
        lists:foreach(fun({Name,Bin}) ->
            true = lists:prefix("aiv", Name),
            {ok, {Module, [{imports, Imports}, {atoms, Atoms}]}} = beam_lib:chunks(Bin, [imports, atoms]),
            Name = atom_to_list(Module) ++ ".beam",
            [] = [A || {_,A} <- Atoms, lists:member(A, [elixir, postgrex, db_connection])
                  orelse lists:prefix("Elixir.", atom_to_list(A))],
            lists:foreach(fun({M,_,_}) ->
                true = lists:keymember(atom_to_list(M) ++ ".beam", 1, Files) orelse
                       case code:which(M) of
                           preloaded -> true;
                           Path when is_list(Path) -> lists:prefix(Otp, Path);
                           _ -> false
                       end
            end, Imports)
        end, Files)
    end, init:get_plain_arguments()),
    {ok, Worker} = file:read_file("console.worker"),
    [_, _] = [json:decode(Line) || Line <- binary:split(Worker, <<"\n">>, [global, trim])],
    halt().' -extra $services
echo 'All four dependency graphs passed. Both Kit profiles and all standalone service bundles passed.'
