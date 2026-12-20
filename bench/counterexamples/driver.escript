#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).

main([]) ->
    code:del_path("."),
    {ok, Sections} = escript:extract("build/driver.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    Trials = maps:from_list([begin
        Name = list_to_atom(filename:rootname(File)),
        {module, Name} = code:load_binary(Name, File, Bytes),
        {string:prefix(filename:rootname(File), Prefix), Name}
    end || {File, Bytes} <- Files, Prefix <- ["trial", "aivapp@@trial"], lists:prefix(Prefix, File)]),
    read(Trials, []).

read(Trials, Acc) ->
    case io:get_line("") of
        eof -> io:put_chars(lists:reverse(Acc));
        Line ->
            [Index, Size | Fields] = string:lexemes(Line, " \n\r"),
            Module = maps:get(Index, Trials),
            {State, Args} = lists:split(list_to_integer(Size), lists:map(fun list_to_integer/1, Fields)),
            Tuple = apply(Module, step, [list_to_tuple(State) | Args]),
            Row = lists:join(" ", lists:map(fun integer_to_list/1, tuple_to_list(Tuple))),
            read(Trials, [[Row, $\n] | Acc])
    end.
