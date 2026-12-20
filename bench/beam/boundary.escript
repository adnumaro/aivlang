#!/usr/bin/env escript
%%! -noinput -no_dot_erlang
%% Run from the repository root with bin/aiv-beam installed. All mutations
%% below target a private copy. No package manager, network or database.
-mode(compile).

main([Root]) ->
    code:del_path("."),
    {ok, Repo} = file:get_cwd(),
    Kit = filename:absname(Root),
    Suffix = binary_to_list(binary:encode_hex(crypto:strong_rand_bytes(12))),
    Temp = filename:absname(filename:join(os:getenv("TMPDIR", "/tmp"), "aiv-beam-" ++ Suffix)),
    ok = file:make_dir(Temp),
    try
        ok = file:change_mode(Temp, 8#700),
        ok = file:set_cwd(Temp),
        {ok, Work} = file:get_cwd(),
        Local = filename:join(Work, "kit"),
        copy_kit(Kit, Local),
        Stage = filename:join(Work, "stage"),
        ok = file:make_dir(Stage),
        lists:foreach(fun(F) ->
            {ok, _} = file:copy(filename:join(Repo, F),
                                filename:join(Stage, filename:basename(F)))
        end, ["packages/adapters/link.escript", "packages/adapters/aiv_bridge.erl",
              "runtime/beam/package.escript"]),
        ok = file:set_cwd(Stage),
        reject_changes(Local),
        {0, _} = run(["link.escript", Local, "decimal", "gleam_stdlib"]),
        ok = file:write_file("aiv_entry.erl", probe()),
        {ok, aiv_entry} = compile:noenv_file("aiv_entry.erl", [deterministic, warnings_as_errors]),
        {0, _} = run(["package.escript"]),
        archive(),
        %% Run from a directory with no BEAM files and no external code path.
        ok = file:set_cwd(Work),
        {0, <<"ok">>} = run([filename:join(Stage, "program.escript")]),
        io:format("External link, notices, precision, Unicode and rejection checks passed.~n")
    after
        ok = file:set_cwd(Repo),
        ok = file:del_dir_r(Temp)
    end.

copy_kit(Kit, Local) ->
    Packages = [
        {"decimal", ["ebin/Elixir.Decimal.beam", "ebin/Elixir.Decimal.Context.beam",
                     "ebin/Elixir.Process.beam", "LICENSE.txt", "ELIXIR-LICENSE", "NOTICE"]},
        {"gleam_stdlib", ["ebin/gleam@string.beam", "ebin/gleam_stdlib.beam", "LICENCE"]}
    ],
    lists:foreach(fun({Package, Names}) ->
        ok = filelib:ensure_path(filename:join([Local, Package, "ebin"])),
        lists:foreach(fun(Name) ->
            {ok, _} = file:copy(filename:join([Kit, Package, Name]),
                                filename:join([Local, Package, Name]))
        end, ["source.sha256", "SHA256SUMS" | Names])
    end, Packages).

reject_changes(Kit) ->
    reject(Kit, "unknown"),
    File = filename:join([Kit, "decimal", "ebin", "Elixir.Decimal.beam"]),
    ok = file:rename(File, File ++ ".saved"),
    ok = file:make_symlink(File ++ ".saved", File),
    reject(Kit, "decimal"),
    ok = file:delete(File),
    %% Matching bytes in a rewritten index cannot authorize a different module.
    Index = filename:join([Kit, "decimal", "SHA256SUMS"]),
    {ok, OriginalIndex} = file:read_file(Index),
    {ok, Good} = file:read_file(File ++ ".saved"),
    {ok, Other} = file:read_file(filename:join([Kit, "decimal", "ebin", "Elixir.Process.beam"])),
    Hash = fun(B) -> binary:encode_hex(crypto:hash(sha256, B), lowercase) end,
    ok = file:write_file(File, Other),
    ok = file:write_file(Index, binary:replace(OriginalIndex, Hash(Good), Hash(Other))),
    reject(Kit, "decimal"),
    ok = file:write_file(Index, OriginalIndex),
    ok = file:delete(File),
    ok = file:rename(File ++ ".saved", File),
    Notice = filename:join([Kit, "decimal", "NOTICE"]),
    {ok, Original} = file:read_file(Notice),
    ok = file:write_file(Notice, <<"changed">>),
    reject(Kit, "decimal"),
    ok = file:write_file(Notice, Original),
    ok = file:write_file("aiv_bridge.beam", <<"existing">>),
    reject(Kit, "decimal"),
    {ok, <<"existing">>} = file:read_file("aiv_bridge.beam"),
    ok = file:delete("aiv_bridge.beam").

reject(Kit, Package) ->
    {1, <<"External link failed:", _/binary>>} = run(["link.escript", Kit, Package]).

archive() ->
    {ok, Sections} = escript:extract("program.escript", []),
    {archive, Bytes} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Bytes, [memory]),
    Names = lists:sort(["aiv_entry.beam", "aiv_bridge.beam", "gleam@string.beam",
        "gleam_stdlib.beam", "Elixir.Decimal.beam", "Elixir.Decimal.Context.beam",
        "Elixir.Process.beam", "AIV-LICENSE-decimal-ELIXIR-LICENSE",
        "AIV-LICENSE-decimal-LICENSE.txt", "AIV-LICENSE-decimal-NOTICE",
        "AIV-LICENSE-gleam_stdlib-LICENCE"]),
    Names = lists:sort([Name || {Name, _} <- Files]).

run(Args) ->
    Port = open_port({spawn_executable, os:find_executable("escript")},
        [binary, exit_status, stderr_to_stdout, {args, Args},
         {env, [{"ERL_LIBS", false}, {"ERL_FLAGS", "+S 2:2 +A 1 -no_dot_erlang"},
                {"ERL_AFLAGS", false}, {"ERL_ZFLAGS", false}]}]),
    collect(Port, <<>>).

collect(Port, Output) ->
    receive
        {Port, {data, Part}} -> collect(Port, <<Output/binary, Part/binary>>);
        {Port, {exit_status, Status}} -> {Status, Output}
    after 15000 -> port_close(Port), error(escript_timeout)
    end.

probe() ->
    """
    -module(aiv_entry).
    -export([main/1]).
    main([]) ->
        {ok, <<"0.3">>} = aiv_bridge:decimal_add(<<"0.1">>, <<"0.2">>),
        {ok, <<"-3.50">>} = aiv_bridge:decimal_add(<<"-4.50">>, <<"+1">>),
        {ok, <<"10000000000000000000000000000000000.00000000000000000000000000000001">>} =
            aiv_bridge:decimal_add(binary:copy(<<"9">>, 34), <<"1.00000000000000000000000000000001">>),
        undefined = get('$decimal_context'),
        lists:foreach(fun(Value) ->
            {error, nil} = aiv_bridge:decimal_add(Value, <<"0">>)
        end, [<<>>, <<"NaN">>, <<"Inf">>, <<"1e9999">>, <<"1.">>, <<"1",10>>, binary:copy(<<"9">>,35)]),
        {ok, <<"ba", 16#301/utf8>>} = aiv_bridge:gleam_reverse(<<"a", 16#301/utf8, "b">>),
        {ok, <<"STRASSE">>} = aiv_bridge:gleam_uppercase(<<"stra", 16#DF/utf8, "e">>),
        {error, nil} = aiv_bridge:gleam_reverse(<<255>>),
        {error, nil} = aiv_bridge:gleam_uppercase(<<16#C2>>),
        {error, nil} = aiv_bridge:gleam_reverse(binary:copy(<<"a">>, 16385)),
        Expected = binary:copy(<<"S">>, 16384),
        {ok, Expected} = aiv_bridge:gleam_uppercase(binary:copy(<<16#DF/utf8>>, 8192)),
        {messages, []} = process_info(self(), messages),
        io:put_chars("ok").
    """.
