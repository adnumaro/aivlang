#!/usr/bin/env escript
-mode(compile).
main([]) ->
    {ok, Sections} = escript:extract("build/main.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, [{Path, Beam}]} = zip:extract(Archive, [memory, {file_list, ["main.beam","aivapp@@main.beam"]}]),
    Main = list_to_atom(filename:rootname(Path)),
    {module, Main} = code:load_binary(Main, Path, Beam),
    run(Main).

run(Main) ->
    case io:get_line("") of
        eof -> ok;
        Line ->
            [Hex, Used, Limit] = string:lexemes(Line, " \n\r"),
            Prefix = binary:decode_hex(list_to_binary(tl(Hex))),
            Value = Main:'band'(Prefix, list_to_integer(Used), list_to_integer(Limit)),
            io:format("~s~n", [binary:encode_hex(Value)]),
            run(Main)
    end.
