#!/usr/bin/env escript
%%! -noinput -no_dot_erlang
%% The linker selects declared modules only. The Kit can also check an
%% isolated driver directory without adding it to the OTP code path.
-mode(compile).
-include_lib("kernel/include/file.hrl").

main(["--check-driver", Root]) ->
    code:del_path("."),
    try
        %% A trailing slash makes lstat follow a final directory symlink.
        Path = filename:absname(Root),
        false = lists:member(filename:basename(Path), [".", ".."]),
        Files = driver(Path),
        true = length(Files) =:= maps:size(maps:from_list(Files)),
        io:put_chars("OK\n")
    catch _:_ -> halt(1)
    end;
main(["--embedded-postgres"]) -> pack(embedded);
main([]) -> pack(postgrex).

pack(Profile) ->
    code:del_path("."),
    {ok, Sections} = escript:extract("program.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Program} = zip:extract(Archive, [memory]),
    {Options, Dependencies} = case Profile of
        embedded ->
            lists:foreach(fun check_embedded/1, Program),
            {[{d, 'AIV_EMBEDDED_POSTGRES'}], []};
        postgrex -> {[], driver(code_path)}
    end,
    {ok, aiv_bundle, Boot} = compile:file("aiv_bundle.erl", [deterministic, binary | Options]),
    Files = [{"aiv_bundle.beam", Boot} | Program ++ Dependencies],
    true = length(Files) =:= maps:size(maps:from_list(Files)),
    ok = escript:create("app.escript",
        [shebang, {comment, "generated"},
         {emu_args, "-no_dot_erlang -env ERL_CRASH_DUMP_SECONDS 0 -escript main aiv_bundle"},
         {archive, lists:keysort(1, Files), []}]).

%% Only compiler-generated BEAMs. The driver is in aiv_entry. Reject a
%% leftover Elixir import even if that dependency exists on the builder.
check_embedded({Name, Bin}) ->
    {ok, {Module, [{imports, Imports}]}} = beam_lib:chunks(Bin, [imports]),
    Name = atom_to_list(Module) ++ ".beam",
    case atom_to_list(Module) of
        "aiv_entry" -> ok;
        "aiv_rt" -> ok;
        "aiv_json" -> ok;
        "aiv@" ++ _ -> ok;
        "aivapp@@" ++ _ -> ok
    end,
    lists:foreach(fun({M,_,_}) ->
        false = M =:= elixir orelse M =:= postgrex orelse lists:prefix("Elixir.", atom_to_list(M))
    end, Imports).

%% Match packages/postgres/mix.lock and the builder's Elixir runtime.
driver(Source) ->
    Pins = [{postgrex,"0.23.1",'Elixir.Postgrex'}, {db_connection,"2.10.3",'Elixir.DBConnection'},
            {decimal,"3.2.1",'Elixir.Decimal'}, {jason,"1.4.5",'Elixir.Jason'},
            {telemetry,"1.4.3",telemetry}],
    case Source of
        code_path -> ok;
        Root ->
            Apps = ["elixir", "logger" | [atom_to_list(A) || {A,_,_} <- Pins]],
            true = contents(Root) =:= lists:sort(Apps)
    end,
    {Version, Elixir} = dependency(Source, elixir, any, elixir),
    {Version, Logger} = dependency(Source, logger, Version, 'Elixir.Logger'),
    Driver = lists:flatmap(fun({App, Vsn, Main}) ->
        {Vsn, Files} = dependency(Source, App, Vsn, Main),
        Files
    end, Pins),
    Driver ++ Elixir ++ Logger.

contents(Path) ->
    {ok, #file_info{type = directory}} = file:read_link_info(Path),
    {ok, Names} = file:list_dir_all(Path),
    lists:sort(Names).

descriptor(code_path, _, Name) -> {code:where_is_file(Name), any};
descriptor(Root, App, Name) ->
    Base = filename:join(Root, atom_to_list(App)),
    ["ebin"] = contents(Base),
    Dir = filename:join(Base, "ebin"),
    Names = contents(Dir),
    lists:foreach(fun(File) ->
        {ok, #file_info{type = regular, links = 1}} = file:read_link_info(filename:join(Dir, File))
    end, Names),
    {filename:join(Dir, Name), Names}.

%% The Kit builds with the Elixir range in packages/postgres/mix.exs.
check_version(elixir, Version) ->
    {match, [Minor]} = re:run(Version, "^1\\.([0-9]+)\\.[0-9]+\\z", [{capture, [1], list}]),
    true = list_to_integer(Minor) >= 15;
check_version(_, _) -> ok.

dependency(Source, App, Expected, Main) ->
    Name = atom_to_list(App) ++ ".app",
    {Path, Inventory} = descriptor(Source, App, Name),
    Dir = filename:dirname(Path),
    regular(Path),
    {ok, [{application, App, Props}]} = file:consult(Path),
    Version = proplists:get_value(vsn, Props),
    true = is_list(Version) andalso (Expected =:= any orelse Version =:= Expected),
    Modules = proplists:get_value(modules, Props),
    [_|_] = Modules,
    case Inventory of
        any -> ok;
        Names ->
            true = length(Props) =:= maps:size(maps:from_list(Props)),
            check_version(App, Version),
            true = lists:member(Main, Modules),
            Names = lists:sort([Name | [atom_to_list(M) ++ ".beam" || M <- Modules]])
    end,
    %% Preserve application startup metadata and upstream attribution.
    %% Do not copy arbitrary descriptor fields or operational settings.
    Keys = [vsn, modules, registered, applications, optional_applications, mod, licenses],
    Fields = [{K,V} || {K,V} <- Props, lists:member(K, Keys)],
    Env = empty_settings(App) ++
        [{K,V} || {K,V} <- proplists:get_value(env, Props, []),
                  lists:member(K, defaults(App))],
    Spec = {application, App, [{env, Env} | Fields]},
    Data = unicode:characters_to_binary(io_lib:format("~tp.~n", [Spec])),
    {Version, [{Name, Data} | [beam(Dir, M) || M <- Modules]]}.

%% Logger requires these keys even when no metadata or options are set.
empty_settings(logger) -> [{metadata,[]}, {start_options,[]}, {translator_inspect_opts,[]}];
empty_settings(_) -> [].

defaults(postgrex) -> [type_server_reap_after, type_server_timeout, json_library];
defaults(elixir) -> [ansi_syntax_colors, check_endianness, dbg_callback, time_zone_database];
defaults(logger) -> [utc_log, truncate, translators, handle_otp_reports, handle_sasl_reports,
                     always_evaluate_messages, sync_threshold, discard_threshold,
                     discard_threshold_periodic_check];
defaults(_) -> [].

beam(Dir, Module) ->
    Name = atom_to_list(Module) ++ ".beam",
    match = re:run(Name, "^[a-zA-Z0-9_.!?]+\\.beam\\z", [{capture, none}]),
    Path = filename:join(Dir, Name),
    regular(Path),
    {ok, Data} = file:read_file(Path),
    %% Drop debug info, documentation and compile options. Check the module
    %% identity before placing its bytes in the flat executable archive.
    {ok, {Module, Stripped}} = beam_lib:strip(Data),
    {Name, Stripped}.

regular(Path) ->
    {ok, #file_info{type = regular}} = file:read_link_info(Path).
