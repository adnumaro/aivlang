#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).
main([]) ->
    {ok, Sections} = escript:extract("build/driver.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Modules} = zip:extract(Archive, [memory, {file_list, ["rack.beam","driver.beam","access.beam"]}]),
    lists:foreach(fun({Path, Bytes}) ->
        Name = list_to_atom(filename:rootname(Path)),
        {module, Name} = code:load_binary(Name, Path, Bytes)
    end, Modules),
    evaluate().

evaluate() ->
    case io:get_line("") of
        eof -> ok;
        Line ->
            [A,B,C,V,Last,Action,Packs,Expected,Serial,Role,Locked] =
                [list_to_integer(X) || X <- string:lexemes(Line, " \n\r")],
            Row = driver:dispatch({A,B,C,V,Last},Action,Packs,Expected,Serial,Role,Locked),
            io:put_chars([lists:join(" ", [integer_to_list(X) || X <- tuple_to_list(Row)]), $\n]),
            evaluate()
    end.
