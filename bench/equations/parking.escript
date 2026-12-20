#!/usr/bin/env escript
-mode(compile).
main([]) ->
    {ok, Sections} = escript:extract("build/main.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, [{Path, Beam}]} = zip:extract(Archive, [memory, {file_list, ["main.beam","aivapp@@main.beam"]}]),
    Main = list_to_atom(filename:rootname(Path)),
    {module, Main} = code:load_binary(Main, Path, Beam),
    300 = Main:main(),
    run(Main).

run(Main) ->
    case io:get_line("") of
        eof -> ok;
        Line ->
            [Minutes, Cents] = [list_to_integer(X) || X <- string:lexemes(Line, " \n\r")],
            io:format("~B~n", [Main:charge(Minutes, Cents)]),
            run(Main)
    end.
