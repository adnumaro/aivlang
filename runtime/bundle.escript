#!/usr/bin/env escript
%%! -noinput -no_dot_erlang
%% Build-time linker. Never walk the project, ERL_LIBS or an ebin directory.
-mode(compile).
-include_lib("kernel/include/file.hrl").

main([]) ->
    code:del_path("."),
    {ok, Sections} = escript:extract("program.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Program} = zip:extract(Archive, [memory]),
    {ok, aiv_bundle, Boot} = compile:file("aiv_bundle.erl", [deterministic, binary]),
    %% Match runtime/postgres/mix.lock and the builder's Elixir runtime.
    {Version, Elixir} = dependency(elixir, any),
    {Version, Logger} = dependency(logger, Version),
    Driver = lists:flatmap(fun({App, Vsn}) ->
        {Vsn, Files} = dependency(App, Vsn),
        Files
    end, [{postgrex,"0.23.1"}, {db_connection,"2.10.3"}, {decimal,"3.2.1"},
          {jason,"1.4.5"}, {telemetry,"1.4.3"}]),
    Files = [{"aiv_bundle.beam", Boot} | Program ++ Driver ++ Elixir ++ Logger],
    true = length(Files) =:= maps:size(maps:from_list(Files)),
    ok = escript:create("app.escript",
        [shebang, {comment, "generated"},
         {emu_args, "-no_dot_erlang -env ERL_CRASH_DUMP_SECONDS 0 -escript main aiv_bundle"},
         {archive, lists:keysort(1, Files), []}]).

dependency(App, Expected) ->
    Name = atom_to_list(App) ++ ".app",
    Path = code:where_is_file(Name),
    Dir = filename:dirname(Path),
    regular(Path),
    {ok, [{application, App, Props}]} = file:consult(Path),
    Version = proplists:get_value(vsn, Props),
    true = is_list(Version) andalso (Expected =:= any orelse Version =:= Expected),
    Modules = proplists:get_value(modules, Props),
    [_|_] = Modules,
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
