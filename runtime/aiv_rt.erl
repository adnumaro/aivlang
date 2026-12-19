%% The four primitives are the only foreign calls exposed to application code.
-module(aiv_rt).
-export([println/1, now/0, get_value/1, put_value/2]).

println(Bin) when is_binary(Bin) ->
    ok = io:put_chars([Bin, <<"\n">>]),
    nil.

now() -> erlang:system_time(second).

%% Private to this BEAM process. No persistence or sharing across runs.
get_value(Key) when is_binary(Key) ->
    case erlang:get({aiv_store, Key}) of
        undefined -> {error, nil};
        Value -> {ok, Value}
    end.

put_value(Key, Value) when is_binary(Key), is_binary(Value) ->
    erlang:put({aiv_store, Key}, Value),
    nil.
