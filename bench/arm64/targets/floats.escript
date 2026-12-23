#!/usr/bin/env escript
-mode(compile).
%% Write the module rows and the cases that go through it. A row computes with
%% two numbers and compares every bit of the result with what Erlang gives here.
%% Usage: floats.escript ROWS.aivl

hard() ->
    [0.0, -0.0, 1.0, -1.0, 0.1, 0.2, 0.3, 0.5, 3.0, -7.0, 16777217.0, 9007199254740991.0, 1.0e-20, 1.0e30, 1.0e-300,
     1.0e300, 1.7976931348623157e308, -1.7976931348623157e308, 2.2250738585072014e-308, 5.0e-324, -5.0e-324].

main([File]) ->
    _ = rand:seed(exsss, {1, 2, 3}),
    Pairs = [{A, B} || A <- hard(), B <- hard()] ++ [{any(), any()} || _ <- lists:seq(1, 250)]
        ++ [{near(), near()} || _ <- lists:seq(1, 250)],
    Results = [[Op, "(", text(A), ", ", text(B), ") == ", text(R)]
               || {A, B} <- Pairs, Op <- ["plus", "minus", "times", "over"], R <- result(Op, A, B)],
    Relations = [["relate(", text(A), ", ", text(B), ") == ", integer_to_list(relation(A, B))]
                 %% 0.0 != -0.0 is N18 in bench/escapes, a fault of the OTP backend.
                 || {A, B} <- Pairs, A =:= B orelse A /= B],
    ok = file:write_file(File, [table("result", Results), table("relation", Relations),
        "plus a:Float b:Float = a +. b\n\nminus a:Float b:Float = a -. b\n\n",
        "times a:Float b:Float = a *. b\n\nover a:Float b:Float = a /. b\n\n",
        "relate a:Float b:Float = bit(a <. b, 1) + bit(a <=. b, 2) + bit(a >. b, 4) + bit(a >=. b, 8)",
        " + bit(a == b, 16) + bit(a != b, 32)\n\n",
        "bit on:Bool value:Int =\n  on -> value\n  _ -> 0\n"]),
    io:format("~p ~p~n", [length(Results), length(Relations)]).

%% A result that is not finite has no row. The case stops has those.
result(Op, A, B) ->
    try [case Op of "plus" -> A + B; "minus" -> A - B; "times" -> A * B; "over" when B == 0 -> B; "over" -> A / B end]
    catch error:badarith -> [] end.

relation(A, B) ->
    lists:sum([V || {true, V} <- [{A < B, 1}, {A =< B, 2}, {A > B, 4}, {A >= B, 8}, {A =:= B, 16}, {A =/= B, 32}]]).

table(Name, Rows) ->
    [Name, " n:Int = case n\n", [["  ", integer_to_list(N), " -> ", Row, "\n"] || {N, Row} <- lists:enumerate(1, Rows)],
     "  _ -> False\n\n"].

%% Any finite bit pattern, and numbers of one size, whose sums and quotients round.
any() ->
    case <<(rand:uniform(1 bsl 64) - 1):64>> of
        <<X/float>> -> X;
        _ -> any()
    end.
near() -> (rand:uniform() - 0.5) * 1000.

text(X) -> float_to_binary(X, [short]).
