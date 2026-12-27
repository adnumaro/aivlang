#!/usr/bin/env escript
%%! -noinput -no_dot_erlang
%% All service profiles embed the PostgreSQL client in aiv_entry.
-mode(compile).

main([]) ->
    code:del_path("."),
    {ok, Sections} = escript:extract("program.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Entries} = zip:extract(Archive, [memory]),
    %% What a site has in its folder static/, and no module.
    {Statics, Program} = lists:partition(fun({Name, _}) -> lists:prefix("static/", Name) end, Entries),
    Modules = maps:from_list([service_module(File) || File <- Program]),
    true = maps:size(Modules) =:= length(Program),
    true = maps:is_key(aiv_entry, Modules),
    maps:foreach(fun(_, Imports) ->
        lists:foreach(fun({M,_,_}) ->
            true = maps:is_key(M, Modules) orelse otp_module(M)
        end, Imports)
    end, Modules),
    {ok, aiv_bundle, Boot} = compile:file("aiv_bundle.erl", [deterministic, binary]),
    Files = [{"aiv_bundle.beam", Boot} | Program],
    ok = escript:create("app.escript",
        [shebang, {comment, "generated"},
         {emu_args, "-no_dot_erlang -env ERL_CRASH_DUMP_SECONDS 0 -escript main aiv_bundle"},
         {archive, lists:keysort(1, Files) ++ lists:keysort(1, Statics), []}]).

%% Accept only compiler-generated modules with matching flat archive names.
service_module({Name, Bin}) ->
    {ok, {Module, [{imports, Imports}]}} = beam_lib:chunks(Bin, [imports]),
    Name = atom_to_list(Module) ++ ".beam",
    [Name] = filename:split(Name),
    case atom_to_list(Module) of
        "aiv_entry" -> ok;
        "aiv_rt" -> ok;
        "aiv_json" -> ok;
        "aiv_search" -> ok;
        "aiv_value" -> ok;
        %% A site whose main calls a service has the client, and the host never starts it.
        "aiv_outbound" -> ok;
        "aiv@" ++ _ -> ok;
        "aivapp@@" ++ _ -> ok
    end,
    {Module, Imports}.

%% A library installed elsewhere on the builder cannot satisfy an import.
otp_module(Module) ->
    case code:which(Module) of
        preloaded -> true;
        Path when is_list(Path) ->
            lists:prefix(filename:split(code:lib_dir()), filename:split(Path));
        _ -> false
    end.
