#!/usr/bin/env escript
-mode(compile).
main([]) ->
    {ok, Sections} = escript:extract("build/main.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    {"main.beam", Beam} = lists:keyfind("main.beam", 1, Files),
    {module, main} = code:load_binary(main, "main.beam", Beam),
    run().

run() ->
    case io:get_line("") of
        eof -> ok;
        Line ->
            [Hex, Used, Limit] = string:lexemes(Line, " \n\r"),
            Prefix = binary:decode_hex(list_to_binary(tl(Hex))),
            Value = main:'band'(Prefix, list_to_integer(Used), list_to_integer(Limit)),
            io:format("~s~n", [binary:encode_hex(Value)]),
            run()
    end.
