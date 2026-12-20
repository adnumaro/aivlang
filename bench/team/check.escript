#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).
main([]) ->
    {ok, Sections} = escript:extract("build/driver.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    Paths = [Prefix ++ Base ++ ".beam" || Prefix <- ["", "aivapp@@"], Base <- ["rack","driver","access"]],
    {ok, Modules} = zip:extract(Archive, [memory, {file_list, Paths}]),
    Prefix = case lists:keymember("aivapp@@driver.beam", 1, Modules) of
        true -> "aivapp@@";
        false -> ""
    end,
    lists:foreach(fun(Base) ->
        Path = Prefix ++ Base ++ ".beam",
        {Path, Bytes} = lists:keyfind(Path, 1, Modules),
        Name = list_to_atom(filename:rootname(Path)),
        {module, Name} = code:load_binary(Name, Path, Bytes)
    end, ["rack","driver","access"]),
    evaluate(list_to_existing_atom(Prefix ++ "driver")).

evaluate(Driver) ->
    case io:get_line("") of
        eof -> ok;
        Line ->
            [A,B,C,V,Last,Action,Packs,Expected,Serial,Role,Locked] =
                [list_to_integer(X) || X <- string:lexemes(Line, " \n\r")],
            Row = Driver:dispatch({A,B,C,V,Last},Action,Packs,Expected,Serial,Role,Locked),
            io:put_chars([lists:join(" ", [integer_to_list(X) || X <- tuple_to_list(Row)]), $\n]),
            evaluate(Driver)
    end.
