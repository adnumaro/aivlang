#!/usr/bin/env escript
-mode(compile).
main([]) ->
    {ok, Sections} = escript:extract("build/main.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    {"main.beam", Beam} = lists:keyfind("main.beam", 1, Files),
    {module, main} = code:load_binary(main, "main.beam", Beam),
    300 = main:main(),
    run().

run() ->
    case io:get_line("") of
        eof -> ok;
        Line ->
            [Minutes, Cents] = [list_to_integer(X) || X <- string:lexemes(Line, " \n\r")],
            io:format("~B~n", [main:charge(Minutes, Cents)]),
            run()
    end.
