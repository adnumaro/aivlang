#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).
%% Load the one approved entry point. Never run the package's main/1.
main([Language, Path]) ->
    code:del_path("."),
    {Name, Bytes} = allocation(Language, Path),
    Allocation = list_to_atom(filename:rootname(Name)),
    {module, Allocation} = code:load_binary(Allocation, Name, Bytes),
    true = erlang:function_exported(Allocation, decide, 2),
    Hash = binary:encode_hex(crypto:hash(sha256, Bytes), lowercase),
    io:format("ready ~s~n", [Hash]),
    loop(Allocation).

allocation("aiv", Path) ->
    {ok, Sections} = escript:extract(Path, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, [Module]} =
        zip:extract(Archive, [memory, {file_list, ["allocation.beam", "aivapp@@allocation.beam"]}]),
    Module;
allocation("gleam", Path) ->
    {ok, Bytes} = file:read_file(filename:join(Path, "allocation.beam")),
    {"allocation.beam", Bytes}.

loop(Allocation) ->
    case io:get_line("") of
        eof -> ok;
        Line ->
            [Seq, Stock, Amount] = [list_to_integer(T) || T <- string:lexemes(Line, " \n")],
            Decision = try Allocation:decide(Stock, Amount)
                       catch _:_ -> invalid end,
            case Decision of
                {ok, N} when is_integer(N), N >= 0, N =< 100 ->
                    io:format("~B ok ~B~n", [Seq, N]);
                {error, N} when N =:= 13; N =:= 14 ->
                    io:format("~B error ~B~n", [Seq, N]);
                _ ->
                    io:format("~B invalid~n", [Seq])
            end,
            loop(Allocation)
    end.
