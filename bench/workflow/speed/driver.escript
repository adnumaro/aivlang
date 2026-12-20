#!/usr/bin/env escript
-mode(compile).
main([Language]) ->
    M = load(Language),
    {ok, Raw} = file:read_file("inputs"),
    rows(M, binary:split(Raw, <<"\n">>, [global])).

load("aiv") ->
    {ok, Sections} = escript:extract("build/driver.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    lists:foreach(fun({Path, Bytes}) ->
        Name = list_to_atom(filename:rootname(Path)),
        {module, Name} = code:load_binary(Name, Path, Bytes)
    end, Files),
    case lists:keymember("aivapp@@workflow.beam", 1, Files) of
        true -> 'aivapp@@workflow';
        false -> workflow
    end;
load("gleam") ->
    true = code:add_patha("build/dev/erlang/trial/ebin"),
    workflow;
load("elixir") ->
    true = code:add_patha("elixir_ebin"),
    true = code:add_patha("ebin"),
    'Elixir.Workflow'.

rows(_, [<<>>]) -> ok;
rows(M, [Header|Lines]) ->
    [N, Reps] = integers(Header),
    {Events, Tail} = lists:split(N, Lines),
    {Answers, Rest} = lists:split(N, Tail),
    repeat(M, tuples(Events), tuples(Answers), Reps),
    rows(M, Rest).

integers(Row) -> [binary_to_integer(V) || V <- binary:split(Row, <<" ">>, [global])].
tuples(Rows) -> [list_to_tuple(integers(Row)) || Row <- Rows].

repeat(_, _, _, 0) -> ok;
repeat(M, Events, Expected, Reps) ->
    Start = erlang:monotonic_time(),
    Out = M:run(Events),
    Elapsed = erlang:monotonic_time() - Start,
    true = Out =:= Expected,
    Digest = lists:foldl(fun(Row, Acc) ->
        lists:foldl(fun(V, A) -> (A * 6449 + V + 1000000007) rem 1000000007 end,
                    Acc, tuple_to_list(Row))
    end, 0, Out),
    io:format("~B ~B~n", [erlang:convert_time_unit(Elapsed, native, nanosecond), Digest]),
    repeat(M, Events, Expected, Reps - 1).
