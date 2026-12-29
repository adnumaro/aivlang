#!/usr/bin/env escript
%% Usage: measure.escript READ.escript MANY.escript, the two programs of check.sh.
-mode(compile).

main([Read, Many]) ->
    load(Read),
    Names = [literal, kept, table],
    %% The loops call the program as another compiled module would.
    Loop = fun(Name, Call) -> io_lib:format("~s(0) -> ok; ~s(N) -> ~s~s(N - 1).~n", [Name, Name, Call, Name]) end,
    Source = ["-module(loop).\n-compile([export_all, nowarn_export_all]).\n", Loop(empty, ""),
        [Loop(Name, io_lib:format("'aivapp@@main':~s(), ", [Name])) || Name <- Names]],
    ok = file:write_file("loop.erl", Source),
    {ok, loop, Beam} = compile:file("loop.erl", [binary]),
    {module, loop} = code:load_binary(loop, "", Beam),
    N = 20000000,
    Best = fun(Name) ->
        loop:Name(1000),
        lists:min([element(1, timer:tc(loop, Name, [N])) || _ <- lists:seq(1, 5)]) * 1000 / N
    end,
    Empty = Best(empty),
    [io:format("a use of ~s: ~.1f ns~n", [Name, Best(Name) - Empty]) || Name <- Names],
    Before = stored(),
    'aivapp@@main':second(),
    io:format("a value of ~b bytes inside another one adds ~b bytes~n",
        [8 * erts_debug:flat_size('aivapp@@main':table()), stored() - Before]),
    load(Many),
    Uses = [list_to_atom("v" ++ integer_to_list(I)) || I <- lists:seq(1, 10000)],
    Times = [element(1, timer:tc('aivapp@@shelf', Use, [], nanosecond)) / 1000 || Use <- Uses],
    io:format("first uses of 10,000 values: ~.1f ms, the last one ~.1f us, the longest ~.1f us~n",
        [lists:sum(Times) / 1000, lists:last(Times), lists:max(Times)]),
    Middle = fun(From) -> lists:nth(50, lists:sort(lists:sublist(Times, From, 100))) end,
    io:format("median of the first hundred ~.1f us, of the last hundred ~.1f us~n", [Middle(1), Middle(9901)]).

stored() -> maps:get(memory, persistent_term:info()).

load(File) ->
    {ok, Sections} = escript:extract(File, []),
    {ok, Files} = zip:extract(proplists:get_value(archive, Sections), [memory]),
    [begin
        Module = list_to_atom(filename:basename(Name, ".beam")),
        {module, Module} = code:load_binary(Module, Name, Beam)
    end || {Name, Beam} <- Files, filename:extension(Name) =:= ".beam"].
