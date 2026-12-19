%% Only compiler-owned modules can call these primitives.
-module(aiv_rt).
-export([println/1, now/0, get_value/1, put_value/2, get_scoped/2, put_scoped/3]).

println(Bin) when is_binary(Bin) ->
    ok = io:put_chars([Bin, <<"\n">>]),
    nil.

now() -> erlang:system_time(second).

%% Private to this BEAM process. No persistence or sharing across runs.
get_value(Key) when is_binary(Key) ->
    lookup({aiv_store, Key}).

%% Resource identity comes from the generated module, never from a key prefix.
get_scoped(Resource, Key) when is_binary(Resource), is_binary(Key) ->
    lookup({aiv_store, Resource, Key}).

lookup(Address) ->
    case erlang:get(Address) of
        undefined -> {error, nil};
        Value -> {ok, Value}
    end.

put_value(Key, Value) when is_binary(Key), is_binary(Value) ->
    erlang:put({aiv_store, Key}, Value),
    nil.

put_scoped(Resource, Key, Value) when is_binary(Resource), is_binary(Key), is_binary(Value) ->
    erlang:put({aiv_store, Resource, Key}, Value),
    nil.
