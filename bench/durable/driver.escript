#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).
%% Load the one approved entry point. Never run the package's main/1.
main([Language, Path]) ->
    code:del_path("."),
    Bytes = allocation(Language, Path),
    {module, allocation} = code:load_binary(allocation, "allocation.beam", Bytes),
    true = erlang:function_exported(allocation, decide, 2),
    Hash = binary:encode_hex(crypto:hash(sha256, Bytes), lowercase),
    io:format("ready ~s~n", [Hash]),
    loop().

allocation("aiv", Path) ->
    {ok, Sections} = escript:extract(Path, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, [{"allocation.beam", Bytes}]} =
        zip:extract(Archive, [memory, {file_list, ["allocation.beam"]}]),
    Bytes;
allocation("gleam", Path) ->
    {ok, Bytes} = file:read_file(filename:join(Path, "allocation.beam")),
    Bytes.

loop() ->
    case io:get_line("") of
        eof -> ok;
        Line ->
            [Seq, Stock, Amount] = [list_to_integer(T) || T <- string:lexemes(Line, " \n")],
            Decision = try allocation:decide(Stock, Amount)
                       catch _:_ -> invalid end,
            case Decision of
                {ok, N} when is_integer(N), N >= 0, N =< 100 ->
                    io:format("~B ok ~B~n", [Seq, N]);
                {error, N} when N =:= 13; N =:= 14 ->
                    io:format("~B error ~B~n", [Seq, N]);
                _ ->
                    io:format("~B invalid~n", [Seq])
            end,
            loop()
    end.
