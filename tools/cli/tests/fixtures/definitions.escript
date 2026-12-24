#!/usr/bin/env escript
%% Says what a definition without parameters is in a built program.
%% Usage: definitions.escript BUILD.escript MODULE.NAME ... MODULE.NAME=MODULE.CALLEE/ARITY ...
%% MODULE.NAME prints whether the value is a constant of the built module or a use computes it.
%% MODULE.NAME=MODULE.CALLEE/ARITY prints how often a use calls that function.
-mode(compile).

main([File | Asked]) ->
    {ok, Sections} = escript:extract(File, []),
    {ok, Files} = zip:extract(proplists:get_value(archive, Sections), [memory]),
    Modules = [load(Name, Beam) || {Name, Beam} <- Files, filename:extension(Name) =:= ".beam"],
    [erlang:trace_pattern({Module, '_', '_'}, true, [call_count]) || Module <- Modules],
    [io:format("~s~n", [answer(One, Modules)]) || One <- Asked].

load(Name, Beam) ->
    Module = list_to_atom(filename:basename(Name, ".beam")),
    {module, Module} = code:load_binary(Module, Name, Beam),
    Module.

answer(One, Modules) ->
    case string:split(One, "=") of
        [Name, Callee] ->
            {Module, Function} = definition(Name),
            [Path, Arity] = string:split(Callee, "/", trailing),
            {Other, Called} = target(Path),
            use(Module, Function, Modules),
            Count = count(Other, Called, list_to_integer(Arity)),
            io_lib:format("~s calls ~s ~p ~s", [Name, Path, Count, case Count of 1 -> "time"; _ -> "times" end]);
        [Name] ->
            {Module, Function} = definition(Name),
            First = use(Module, Function, Modules),
            Calls = lists:sum([count(M, F, A) || M <- Modules, {F, A} <- M:module_info(functions), F =/= module_info]) - 1,
            Stored = Calls =:= 0 andalso erts_debug:same(First, Module:Function()),
            io_lib:format("~s ~s", [Name, case Stored of true -> "is a constant"; false -> "is computed at each use" end])
    end.

use(Module, Function, Modules) ->
    [erlang:trace_pattern({M, '_', '_'}, restart, [call_count]) || M <- Modules],
    Module:Function().

count(Module, Function, Arity) ->
    case erlang:trace_info({Module, Function, Arity}, call_count) of
        {call_count, Count} when is_integer(Count) -> Count;
        _ -> 0
    end.

definition(Name) ->
    {Module, Function} = split(Name),
    {list_to_atom("aivapp@@" ++ Module), Function}.

target(Path) ->
    {Module, Function} = split(Path),
    case Module of
        "aiv@" ++ _ -> {list_to_atom(Module), Function};
        _ -> {list_to_atom("aivapp@@" ++ Module), Function}
    end.

split(Path) ->
    [Function | Module] = lists:reverse(string:split(Path, ".", all)),
    {lists:flatten(string:replace(lists:append(lists:reverse(Module)), "/", "@", all)), list_to_atom(Function)}.
