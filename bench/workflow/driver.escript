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
rows(M, [N|Lines]) ->
    Count = binary_to_integer(N),
    {Head, Rest} = lists:split(Count,Lines),
    Events = [list_to_tuple([binary_to_integer(V) || V <- binary:split(L,<<" ">>,[global])])
              || L <- Head],
    Responses = M:run(Events),
    Count = length(Responses),
    io:put_chars([io_lib:format("~B ~B ~B ~B ~B~n", tuple_to_list(R)) || R <- Responses]),
    rows(M,Rest).
