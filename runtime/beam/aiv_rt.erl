%% Only compiler-owned modules can call these primitives.
-module(aiv_rt).
-behaviour(gen_server).
-export([println/1, tap/2, now/0, get_value/1, put_value/2, get_scoped/2, put_scoped/3, asked/3, signed_in/0]).
-export([stage_once/4, commit_once/4, confirm_once/5, confirm_mismatch/1]).
-export([observe_once/1, init/1, handle_call/3, handle_cast/2]).

%% A write fails if the output is closed. The entry of a console program ends it for that,
%% see console.hrl, so wait for it. Anywhere else the text is lost and the caller goes on.
unread() ->
    #{filters := Filters} = logger:get_primary_config(),
    case lists:keymember(aiv_output, 1, Filters) of
        true -> receive after 5000 -> halt(1) end;
        false -> ok
    end.

println(Bin) when is_binary(Bin) ->
    try ok = io:put_chars([Bin, <<"\n">>])
    catch error:terminated -> unread()
    end,
    nil.

tap(Site, Value) ->
    case os:getenv("AIV_TRACE") of
        "1" ->
            Shape = case Value of
                {error, _} -> error;
                {ok, _} -> ok;
                _ -> value
            end,
            log_event([{event, aiv_trace}, {site, Site}, {shape, Shape}]);
        _ -> ok
    end,
    Value.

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

%% A view reads the record of its service through the host that runs it (packages/http/pages.hrl).
%% It never has the database, the key or the credential of the person. The host ends it if
%% there is no answer.
asked(Question, Record, Value) ->
    Host = erlang:get(aiv_host),
    Tag = make_ref(),
    Host ! {aiv_asked, self(), Tag, {Question, Record, Value}},
    receive {Tag, Answer} -> Answer end.

signed_in() -> asked(<<"signed_in">>, <<>>, nil).

%% The once ledger is shared by all callers on this node. Keep the winning
%% PID for the lifetime of the VM, even if it dies. Starting an empty ledger
%% after a failure could acknowledge an already committed request twice.
-define(OWNER, {?MODULE, once_owner}).

stage_once(Resource, Key, Revision, Value) ->
    call_once({stage, Resource, {Key, Revision, Value}}).

commit_once(Resource, Key, Expected, Id) ->
    call_once({commit, Resource, {Key, Expected, Id}}).

confirm_once(Resource, Key, Expected, Id, Value) ->
    call_once({confirm, Resource, {Key, Expected, Id, Value}}).

confirm_mismatch(Resource) ->
    call_once({confirm, Resource, mismatch}).

%% Erlang diagnostics only. Aiv code cannot register or replace the observer.
observe_once(Pid) when Pid =:= off; is_pid(Pid), node(Pid) =:= node() ->
    call_once({observe, Pid}).

call_once(Request) ->
    try gen_server:call(owner(), Request, infinity)
    catch exit:_ -> exit(aiv_once_unavailable)
    end.

owner() ->
    case persistent_term:get(?OWNER, undefined) of
        undefined ->
            %% Concurrent first callers may start candidates. Only the winner
            %% finishes init, unlinked from the caller that started it.
            case gen_server:start(?MODULE, [], []) of
                {ok, Pid} -> Pid;
                ignore -> persistent_term:get(?OWNER);
                {error, _} -> exit(aiv_once_unavailable)
            end;
        Pid -> Pid
    end.

init([]) ->
    Trace = os:getenv("AIV_TRACE") =:= "1",
    try persistent_term:put_new(?OWNER, self()) of
        ok -> {ok, {Trace, off}}
    catch error:badarg -> ignore
    end.

handle_call({observe, Observer}, _From, {Trace, _})
        when Observer =:= off; is_pid(Observer), node(Observer) =:= node() ->
    {reply, self(), {Trace, Observer}};
handle_call({Op, Resource, Args}, _From, Diagnostics)
        when is_binary(Resource), (Op =:= stage orelse Op =:= commit orelse Op =:= confirm) ->
    Address = {aiv_once, Resource},
    State = case erlang:get(Address) of
        undefined -> #{drafts => #{}, published => #{}, receipts => #{}};
        Existing -> Existing
    end,
    {Reply, Outcome} = case transition(Op, Args, State) of
        {write, Value, Next} ->
            %% One mutation installs the publication and the receipt together.
            erlang:put(Address, Next),
            {{ok, Value}, applied};
        {ok, _} = Ok when Op =:= confirm -> {Ok, confirmed};
        {ok, _} = Ok -> {Ok, replayed};
        {error, Reason} = Error -> {Error, Reason}
    end,
    notify(Diagnostics, Resource, Op, Outcome),
    {reply, Reply, Diagnostics};
handle_call(_, _, Diagnostics) ->
    {reply, {error, invalid}, Diagnostics}.

handle_cast(_, Diagnostics) -> {noreply, Diagnostics}.

notify({false, off}, _, _, _) -> ok;
notify({Trace, Observer}, Resource, Op, Outcome) ->
    Fields = [{resource, Resource}, {operation, Op}, {outcome, Outcome},
              {wrote, Outcome =:= applied}],
    case Observer of
        off -> ok;
        _ -> Observer ! {aiv_once, maps:from_list(Fields)}
    end,
    case Trace of
        false -> ok;
        true -> log_event([{event, aiv_once} | Fields])
    end.

%% Unavailable stderr must not affect a return value or roll back a write.
log_event(Fields) ->
    try
        Line = json:encode_key_value_list(Fields, fun json:encode_value/2),
        io:put_chars(standard_error, [Line, "\n"])
    catch _:_ -> ok
    end.

transition(stage, {Key, Revision, Value}, #{drafts := Drafts} = State)
        when is_binary(Key), Key =/= <<>>,
             is_integer(Revision), Revision > 0, is_binary(Value) ->
    case Drafts of
        #{Key := {Revision, Value}} -> {ok, nil};
        #{Key := {Revision, _}} -> {error, conflict};
        #{Key := {Current, _}} when Current > Revision -> {error, stale};
        _ ->
            Next = Drafts#{Key => {Revision, Value}},
            {write, nil, State#{drafts := Next}}
    end;
transition(commit, {Key, Expected, Id}, State)
        when is_binary(Key), Key =/= <<>>,
             is_integer(Expected), Expected > 0, is_binary(Id), Id =/= <<>> ->
    %% A lost response can be recovered even after a later edit.
    case State of
        #{receipts := #{Id := {Key, Expected, Value}}} -> {ok, Value};
        #{receipts := #{Id := _}} -> {error, conflict};
        #{drafts := #{Key := {Expected, Value}}} ->
            publish_once(Key, Expected, Id, Value, State);
        #{drafts := #{Key := _}} -> {error, stale};
        _ -> {error, missing}
    end;
transition(confirm, {Key, Expected, Id, Value}, State) ->
    case State of
        #{receipts := #{Id := {Key, Expected, Value}}} -> {ok, Value};
        _ -> {error, mismatch}
    end;
transition(confirm, _, _) -> {error, mismatch};
transition(_, _, _) -> {error, invalid}.

publish_once(Key, Revision, Id, Value, State) ->
    #{published := Published, receipts := Receipts} = State,
    Target = {Key, Revision},
    case is_map_key(Target, Published) of
        true -> {error, duplicate};
        false ->
            {write, Value, State#{
                published := Published#{Target => Id},
                receipts := Receipts#{Id => {Key, Revision, Value}}
            }}
    end.
