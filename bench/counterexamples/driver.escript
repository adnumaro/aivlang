#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).

main([]) ->
    code:del_path("."),
    {ok, Sections} = escript:extract("build/driver.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    lists:foreach(fun load/1, Files),
    read([]).

load({"trial" ++ _ = File, Bytes}) ->
    Name = list_to_atom(filename:rootname(File)),
    {module, Name} = code:load_binary(Name, File, Bytes);
load(_) -> ok.

read(Acc) ->
    case io:get_line("") of
        eof -> io:put_chars(lists:reverse(Acc));
        Line ->
            [Index, Size | Fields] = string:lexemes(Line, " \n\r"),
            Module = list_to_existing_atom("trial" ++ Index),
            {State, Args} = lists:split(list_to_integer(Size), lists:map(fun list_to_integer/1, Fields)),
            Tuple = apply(Module, step, [list_to_tuple(State) | Args]),
            Row = lists:join(" ", lists:map(fun integer_to_list/1, tuple_to_list(Tuple))),
            read([[Row, $\n] | Acc])
    end.
