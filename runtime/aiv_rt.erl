%% Only compiler-owned modules can call these primitives.
-module(aiv_rt).
-export([println/1, now/0, get_value/1, put_value/2, get_scoped/2, put_scoped/3]).
-export([stage_once/4, commit_once/4, confirm_once/5]).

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

%% Keep the current drafts and all successful requests in one process-local entry.
once_state(Resource) ->
    case erlang:get({aiv_once, Resource}) of
        undefined -> #{drafts => #{}, published => #{}, receipts => #{}};
        State -> State
    end.

stage_once(Resource, Key, Revision, Value)
        when is_binary(Resource), is_binary(Key), Key =/= <<>>,
             is_integer(Revision), Revision > 0, is_binary(Value) ->
    State = once_state(Resource),
    #{drafts := Drafts} = State,
    case Drafts of
        #{Key := {Revision, Value}} -> {ok, nil};
        #{Key := {Revision, _}} -> {error, conflict};
        #{Key := {Current, _}} when Current > Revision -> {error, stale};
        _ ->
            Next = Drafts#{Key => {Revision, Value}},
            erlang:put({aiv_once, Resource}, State#{drafts := Next}),
            {ok, nil}
    end;
stage_once(_, _, _, _) ->
    {error, invalid}.

commit_once(Resource, Key, Expected, Id)
        when is_binary(Resource), is_binary(Key), Key =/= <<>>,
             is_integer(Expected), Expected > 0, is_binary(Id), Id =/= <<>> ->
    State = once_state(Resource),
    %% A lost response can be recovered even after a later edit.
    case State of
        #{receipts := #{Id := {Key, Expected, Value}}} -> {ok, Value};
        #{receipts := #{Id := _}} -> {error, conflict};
        #{drafts := #{Key := {Expected, Value}}} ->
            publish_once(Resource, Key, Expected, Id, Value, State);
        #{drafts := #{Key := _}} -> {error, stale};
        _ -> {error, missing}
    end;
commit_once(_, _, _, _) ->
    {error, invalid}.

publish_once(Resource, Key, Revision, Id, Value, State) ->
    #{published := Published, receipts := Receipts} = State,
    Target = {Key, Revision},
    case is_map_key(Target, Published) of
        true -> {error, duplicate};
        false ->
            %% Publish and record the receipt with a single dictionary write.
            erlang:put({aiv_once, Resource}, State#{
                published := Published#{Target => Id},
                receipts := Receipts#{Id => {Key, Revision, Value}}
            }),
            {ok, Value}
    end.

confirm_once(Resource, Key, Expected, Id, Value) ->
    case once_state(Resource) of
        #{receipts := #{Id := {Key, Expected, Value}}} -> {ok, Value};
        _ -> {error, mismatch}
    end.
