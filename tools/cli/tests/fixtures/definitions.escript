#!/usr/bin/env escript
%% Says what a definition without parameters is in a built program.
%% Usage: definitions.escript BUILD.escript MODULE.NAME ... MODULE.NAME=MODULE.CALLEE/ARITY ...
%% MODULE.NAME prints whether the value is a constant of the built module, or whether the
%% program computes it once or at each use.
%% MODULE.NAME=MODULE.CALLEE/ARITY prints how often the first use calls that function.
%% MODULE.NAME*N lets N processes use the name at the same moment. It prints whether all of
%% them hold the one value that the program keeps.
-mode(compile).

main([File | Asked]) ->
    {ok, Sections} = escript:extract(File, []),
    {ok, Files} = zip:extract(proplists:get_value(archive, Sections), [memory]),
    Modules = [load(Name, Beam) || {Name, Beam} <- Files, filename:extension(Name) =:= ".beam"],
    [erlang:trace_pattern({Module, '_', '_'}, true, [call_count]) || Module <- Modules],
    [begin forget(), io:format("~s~n", [answer(One, Modules)]) end || One <- Asked].

load(Name, Beam) ->
    Module = list_to_atom(filename:basename(Name, ".beam")),
    {module, Module} = code:load_binary(Module, Name, Beam),
    Module.

%% Each question starts like a program that has used nothing.
forget() -> [persistent_term:erase(Key) || {{aiv_value, _, _} = Key, _} <- persistent_term:get()].

answer(One, Modules) ->
    case string:lexemes(One, "=*") of
        [Name, Callee] ->
            {Module, Function} = definition(Name),
            case lists:member($*, One) of
                true -> together(Name, Module, Function, list_to_integer(Callee));
                false ->
                    [Path, Arity] = string:split(Callee, "/", trailing),
                    {Other, Called} = target(Path),
                    use(Module, Function, Modules),
                    Count = count(Other, Called, list_to_integer(Arity)),
                    io_lib:format("~s calls ~s ~p ~s", [Name, Path, Count, case Count of 1 -> "time"; _ -> "times" end])
            end;
        [Name] ->
            {Module, Function} = definition(Name),
            First = use(Module, Function, Modules),
            Before = calls(Modules),
            Second = use(Module, Function, Modules),
            Again = calls(Modules) - count(aiv_value, kept, 2),
            Same = Again =:= 0 andalso erts_debug:same(First, Second),
            io_lib:format("~s ~s", [Name, case Same of
                true when Before =:= 0 -> "is a constant";
                true -> "is computed once";
                false -> "is computed at each use"
            end])
    end.

together(Name, Module, Function, N) ->
    Parent = self(),
    Use = fun() -> receive go -> Parent ! {self(), Module:Function()} end end,
    Pids = [spawn_link(Use) || _ <- lists:seq(1, N)],
    [Pid ! go || Pid <- Pids],
    %% A message copies a value, but not one that the program keeps.
    Values = [receive {Pid, Value} -> Value end || Pid <- Pids],
    Kept = persistent_term:get({aiv_value, Module, Function}),
    Shared = length([Value || Value <- Values, erts_debug:same(Value, Kept)]),
    io_lib:format("~s is one value in ~b of ~b processes", [Name, Shared, N]).

use(Module, Function, Modules) ->
    [erlang:trace_pattern({M, '_', '_'}, restart, [call_count]) || M <- Modules],
    Module:Function().

%% The use itself is one of the calls that the trace counts.
calls(Modules) ->
    lists:sum([count(M, F, A) || M <- Modules, {F, A} <- M:module_info(functions), F =/= module_info]) - 1.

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
