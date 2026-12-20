#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).
%% Use a single BEAM process and load only the reviewed operation module.
main([Language, Task, Rounds, Samples]) ->
    code:del_path("."),
    {module, Trial} = load(Language),
    Apply = case Task of
        "pool" -> fun({State, A, B, C}) -> Trial:apply_event(State, A, B, C) end;
        "power" -> fun({State, A, B, C, D}) -> Trial:apply_event(State, A, B, C, D) end;
        "signal" -> fun({A, B, C, D}) -> Trial:apply_event(A, B, C, D) end
    end,
    Rows = read([]),
    ok = io:put_chars([encode(Task, Apply(Row)) || Row <- Rows]),
    case list_to_integer(Samples) of
        0 -> ok;
        Count ->
            N = list_to_integer(Rounds),
            Warmup = batch(Apply, Rows, N, 0),
            lists:foreach(fun(_) ->
                Start = erlang:monotonic_time(nanosecond),
                Warmup = batch(Apply, Rows, N, 0),
                Elapsed = erlang:monotonic_time(nanosecond) - Start,
                io:format("~B ~B~n", [Elapsed, Warmup])
            end, lists:seq(1, Count))
    end.

load("aiv") ->
    {ok, Sections} = escript:extract("build/driver.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, [{Path, Bytes}]} =
        zip:extract(Archive, [memory, {file_list, ["trialop.beam","aivapp@@trialop.beam"]}]),
    code:load_binary(list_to_atom(filename:rootname(Path)), Path, Bytes);
load("gleam") ->
    code:load_abs(filename:absname("build/dev/erlang/trial/ebin/trialop")).

read(Acc) ->
    case io:get_line("") of
        eof -> lists:reverse(Acc);
        Line ->
            Fields = [list_to_integer(V) || V <- string:lexemes(Line, " \n\r")],
            Row = case Fields of
                [A,B,C,D,E | Args] -> list_to_tuple([{A,B,C,D,E} | Args]);
                [A,B,C,D] -> {A,B,C,D}
            end,
            read([Row | Acc])
    end.

encode("signal", N) when is_integer(N) -> [integer_to_list(N), $\n];
encode(Task, {A,B,C,D,E,F}) when Task =/= "signal" ->
    [lists:join(" ", [integer_to_list(X) || X <- [A,B,C,D,E,F]]), $\n].

%% Each pass covers every input in the same order. Checksum uses every field.
batch(_, _, 0, Sum) -> Sum;
batch(Apply, Rows, N, Sum) ->
    batch(Apply, Rows, N - 1, pass(Apply, Rows, 1, Sum)).

pass(_, [], _, Sum) -> Sum;
pass(Apply, [Row | Rows], I, Sum) ->
    Delta = case Apply(Row) of
        {A,B,C,D,E,F} -> A + 2*B + 3*C + 4*D + 5*E + 6*F;
        V -> V
    end,
    pass(Apply, Rows, I + 1, Sum + I*Delta).
