#!/usr/bin/env escript
%% The median of five runs in one VM, each after a garbage collection.
main([File]) ->
    {ok, Sections} = escript:extract(File, []),
    {ok, Files} = zip:extract(proplists:get_value(archive, Sections), [memory]),
    [{module, _} = code:load_binary(list_to_atom(filename:rootname(Name)), Name, Beam) || {Name, Beam} <- Files],
    [begin
        {Build, Page} = timer:tc(fun() -> 'aivapp@@main':Make(N) end),
        Render = fun() -> erlang:garbage_collect(), timer:tc(fun() -> byte_size('aiv@html':render(Page)) end) end,
        {Time, Size} = lists:nth(3, lists:sort([Render() || _ <- lists:seq(1, 5)])),
        io:format("~s ~b: ~b bytes, ~.1f ms to build the value, ~.1f ms to render it~n", [Make, N, Size, Build / 1000, Time / 1000])
    end || {Make, N} <- [{rows, 5000}, {rows, 10000}, {rows, 20000}, {rows, 40000}, {deep, 10000}, {deep, 100000}, {deep, 1000000}]].
