%% Only the adapters selected by the compiler are exported.
-module(aiv_bridge).

-ifdef(AIV_DECIMAL).
-export([decimal_add/2]).
-endif.
-ifdef(AIV_GLEAM_STDLIB).
-export([gleam_reverse/1, gleam_uppercase/1]).
-endif.

-ifdef(AIV_DECIMAL).
decimal_add(A, B) when byte_size(A) =< 34, byte_size(B) =< 34 ->
    bounded(fun() ->
        %% Enough for two aligned 34-byte literals, including a carry.
        C = 'Elixir.Decimal.Context':get(),
        'Elixir.Decimal.Context':set(C#{precision := 70}),
        Sum = 'Elixir.Decimal':add(number(A), number(B)),
        'Elixir.Decimal':to_string(Sum, normal)
    end);
decimal_add(_, _) -> {error, nil}.

number(Text) ->
    %% Reject non-finite numbers and exponents before calling Decimal.
    match = re:run(Text, <<"\\A[+-]?[0-9]+(?:\\.[0-9]+)?\\z">>, [{capture, none}]),
    'Elixir.Decimal':new(Text).
-endif.

-ifdef(AIV_GLEAM_STDLIB).
gleam_reverse(Text) -> string_op(fun gleam@string:reverse/1, Text).
gleam_uppercase(Text) -> string_op(fun gleam@string:uppercase/1, Text).

string_op(Op, Text) when byte_size(Text) =< 16384 ->
    bounded(fun() ->
        Text = unicode:characters_to_binary(Text),
        Op(Text)
    end);
string_op(_, _) -> {error, nil}.
-endif.

%% A short-lived worker gives Decimal a private context. Its monitor is the
%% only result channel, so a timeout cannot leave a late reply in the caller.
%% These limits bound ordinary work. The linked modules still run on this VM.
bounded(Op) ->
    Run = fun() ->
        Result = try
            Value = Op(),
            true = is_binary(Value) andalso byte_size(Value) =< 65536,
            Value = unicode:characters_to_binary(Value),
            {ok, Value}
        catch _:_ -> {error, nil}
        end,
        exit(Result)
    end,
    Limit = #{size => 1048576, kill => true, error_logger => false},
    {Pid, Ref} = spawn_opt(Run, [monitor, {max_heap_size, Limit}]),
    receive
        {'DOWN', Ref, process, Pid, {ok, Value}} -> {ok, Value};
        {'DOWN', Ref, process, Pid, _} -> {error, nil}
    after 1000 ->
        exit(Pid, kill),
        demonitor(Ref, [flush]),
        {error, nil}
    end.
