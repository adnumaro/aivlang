%% Settle one external effect whose reply can be lost. The checked Aiv entry
%% votes on every revision. This host only fixes the order of the steps.
%% 1. Commit the intent. 2. Call the provider with no transaction open.
%% 3. Commit what the program concluded. A crash or a lost reply leaves an open
%% record, and an open record is only ever looked up, never charged again.
-define(PAYMENT_CALL, 120000).

payment([Action, Name]) ->
    process_flag(sensitive, true),
    ok = io:setopts(standard_io, [binary, {encoding, latin1}]),
    try
        Ns = pg_namespace(Name),
        State = pg_open(Name),
        {_, _, Env, _} = aiv_storage(),
        true = os:unsetenv(Env),
        ok = ledger_clear_database(),
        case Action of
            "submit" -> payment_lines(fun(Line) -> payment_submit(Line, Ns, State) end);
            "events" -> payment_lines(fun(Line) -> payment_event(Line, Ns, State) end);
            "reconcile" -> [payment_print(payment_reconcile(Row, Ns, State))
                            || Row <- payment_latest(Ns, State), payment_open(Row)];
            "status" -> [payment_print((payment_report(Key, status, V, Value))#{open => payment_open(Row)})
                         || {Key, V, Value} = Row <- payment_latest(Ns, State)]
        end
    catch _:_ ->
        %% A committed intent stays open. The next pass looks it up.
        io:put_chars(standard_error, "Aiv payments unavailable. Reconcile before submitting again.\n"),
        halt(74)
    end;
payment(_) -> halt(64).

payment_lines(Run) ->
    case file:read_line(standard_io) of
        eof -> ok;
        {ok, Line} -> payment_print(Run(Line)), payment_lines(Run)
    end.

payment_print(Reply) -> ok = file:write(standard_io, [encode_reply(Reply), $\n]).

payment_report(Key, Result, V, Value) ->
    #{key => Key, result => Result, version => V, stage => maps:get(<<"stage">>, Value, null)}.

%% The host stamps the deadline. A client that supplies one is refused.
payment_submit(Line, Ns, State) ->
    try
        #{<<"key">> := Key, <<"value">> := Intent} = Input = payment_json(Line),
        true = map_size(Input) =:= 2 andalso is_map(Intent),
        false = is_map_key(<<"expires">>, Intent),
        identifier(Key),
        {Key, Intent}
    of
        {Id, Wanted} -> payment_intent(Id, Wanted, Ns, State)
    catch _:_ -> #{error => invalid} end.

payment_intent(Key, Intent, Ns, State) ->
    {Seconds, _} = payment_policy(),
    Expires = erlang:system_time(second) + Seconds,
    case payment_step(State, payment_id(<<"intent">>, Key), Key,
                      fun(0, _) -> Intent#{<<"expires">> => Expires}; (_, Old) -> Old end) of
        {commit, 1, Value} ->
            %% Only the process that committed the first revision gets here.
            Token = payment_token(Ns, Key, Value),
            Next = payment_next(charge, [Token], Value, ?PAYMENT_CALL),
            payment_settle(State, Key, 1, Next);
        {reject, Reason, V, Value} -> (payment_report(Key, reject, V, Value))#{reason => Reason};
        {_, V, Value} ->
            Same = maps:remove(<<"expires">>, payment_first(State, Key)) =:= Intent,
            payment_report(Key, case Same of true -> replay; false -> conflict end, V, Value)
    end.

payment_reconcile({Key, V, Value}, Ns, State) ->
    Token = payment_token(Ns, Key, payment_first(State, Key)),
    Found = payment_next(lookup, [Token], Value, ?PAYMENT_CALL),
    Next = payment_next(review, [erlang:system_time(second)], Found, 1000),
    payment_settle(State, Key, V, Next).

%% A verified event can win the race with a slower reply. Never apply a
%% conclusion to a revision that it was not derived from.
payment_settle(State, Key, V, Next) ->
    Id = payment_id(<<"outcome">>, [Key, 0, integer_to_binary(V)]),
    payment_outcome(Key, payment_step(State, Id, Key, fun
        (Current, _) when Current =:= V -> Next;
        (_, Old) -> Old
    end)).

payment_outcome(Key, {reject, Reason, V, Value}) ->
    (payment_report(Key, reject, V, Value))#{reason => Reason};
payment_outcome(Key, {Result, V, Value}) -> payment_report(Key, Result, V, Value).

%% The event names the payment by the key that the provider received. Compare
%% the whole key, so an event for another payload or namespace cannot match.
payment_event(Line, Ns, State) ->
    try payment_verified(Line) of
        {Id, Key, Token, Status, Reference} ->
            First = payment_first(State, Key),
            case First =/= none andalso payment_token(Ns, Key, First) =:= Token of
                false -> #{error => unknown_payment};
                true ->
                    Next = fun(_, Old) -> payment_next(event, [Status, Reference], Old, 1000) end,
                    payment_outcome(Key, payment_step(State, payment_id(<<"event">>, Id), Key, Next))
            end
    catch _:_ -> #{error => unverified} end.

%% HMAC-SHA256 over the time and the exact body bytes. A captured event stops
%% verifying after five minutes. A repeated one is found by its identifier.
payment_verified(Line) ->
    #{<<"signature">> := Signature, <<"body">> := Body} = payment_json(Line),
    {match, [Time, Given]} = re:run(Signature, <<"\\At=([0-9]{1,12}),v1=([0-9a-f]{64})\\z">>,
                                    [{capture, all_but_first, binary}]),
    {_, Env} = payment_policy(),
    Secret = list_to_binary(os:getenv(Env)),
    true = byte_size(Secret) >= 16,
    Mac = crypto:mac(hmac, sha256, Secret, [Time, $., Body]),
    true = crypto:hash_equals(Mac, binary:decode_hex(Given)),
    true = abs(erlang:system_time(second) - binary_to_integer(Time)) =< 300,
    #{<<"id">> := Id, <<"key">> := Token, <<"status">> := Status, <<"reference">> := Reference} =
        payment_json(Body),
    true = lists:all(fun is_binary/1, [Id, Token, Status, Reference]) andalso Id =/= <<>>,
    Size = byte_size(Token) - 65,
    <<Key:Size/binary, ".", _:64/binary>> = Token,
    identifier(Key),
    {Id, Key, Token, Status, Reference}.

payment_json(Bytes) when byte_size(Bytes) =< 65536 ->
    {Json, _, Rest} = json:decode(Bytes, ok, #{
        object_start => fun(_) -> #{} end,
        object_push => fun field/3,
        object_finish => fun(M, Outer) -> {M, Outer} end
    }),
    <<>> = string:trim(Rest, both, " \r\n\t"),
    Json.

payment_id(Kind, Parts) ->
    binary:encode_hex(crypto:hash(sha256, [<<"aiv/payment/1">>, 0, Kind, 0, Parts]), lowercase).

%% The key is derived from the committed first revision, which nothing can
%% rewrite. The same payment always sends the same key, and a different payload
%% can never reuse it. Sorted JSON keeps it stable across OTP releases.
payment_token(Ns, Key, First) ->
    Sorted = json:encode(First, fun
        (Map, Encode) when is_map(Map) ->
            json:encode_key_value_list(lists:sort(maps:to_list(Map)), Encode);
        (Value, Encode) -> json:encode_value(Value, Encode)
    end),
    <<Key/binary, ".", (payment_id(<<"key">>, [Ns, 0, Key, 0, Sorted]))/binary>>.

%% One short transaction. `Next` sees the row that the locks protect, and the
%% checked entry votes on the result like on any other write.
payment_step({postgres, Pool, Storage}, Id, Key, Next) ->
    {ok, Result} = pg_transaction(Pool, fun(Conn) ->
        pg_authorize(Conn, Storage),
        State = {postgres, Conn, Storage},
        Prior = prior(Id, Key, State),
        {V, Value} = row(Key, State),
        case Prior =:= none andalso Next(V, Value) of
            false -> {duplicate, V, Value};
            Value -> {unchanged, V, Value};
            New ->
                Command = #{<<"id">> => Id, <<"key">> => Key, <<"version">> => V, <<"value">> => New},
                case vote(Command, Value) of
                    commit ->
                        _ = persist(iolist_to_binary(json:encode(Command)), Command, State),
                        {commit, V + 1, New};
                    {reject, Reason} -> {reject, Reason, V, Value}
                end
        end
    end, [{timeout, 5000}]),
    Result.

payment_first({postgres, Pool, {Schema, Seal} = Storage}, Key) ->
    {ok, First} = pg_transaction(Pool, fun(Conn) ->
        pg_authorize(Conn, Storage),
        case pg_load(Conn, Seal, <<"aiv_payment_first">>, <<
            "SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
            ".ledger WHERE entity_key=$1 AND revision=1"
        >>, [seal_index(Seal, <<"entity">>, Key)]) of
            none -> none;
            #{<<"key">> := Key, <<"value">> := Value} -> Value
        end
    end, [{timeout, 5000}]),
    First.

%% shortcut: each pass opens the whole history, add an index of open payments
%% when a namespace holds more than a pass can read.
payment_latest(Ns, {postgres, Pool, {Schema, Seal} = Storage}) ->
    {ok, Rows} = pg_transaction(Pool, fun(Conn) ->
        pg_start(Conn, Ns, Storage),
        pg_cursor(Conn, Schema),
        Table = ets:new(payments, [private]),
        _ = pg_walk(Conn, Seal, fun(_, #{<<"key">> := Key, <<"version">> := V, <<"value">> := Value}, _) ->
            true = ets:insert(Table, {Key, V + 1, Value}),
            ok
        end),
        lists:sort(ets:tab2list(Table))
    end, [{timeout, infinity}]),
    Rows.

%% Open means that the program would escalate the record at its deadline.
payment_open({_, _, #{<<"expires">> := Expires} = Value}) ->
    payment_next(review, [Expires], Value, 1000) =/= Value.

%% A program that fails or runs too long concludes nothing. The record stays
%% as it was, which keeps it open.
payment_next(Operation, Args, Value, Limit) ->
    Shape = aiv_schema(),
    Record = decode_record(Shape, Value),
    {Pid, Ref} = spawn_opt(fun() ->
        process_flag(sensitive, true),
        exit({concluded, web_encode(Shape, payment_call(Operation, Args ++ [Record]))})
    end, [monitor, {max_heap_size, #{size => 4000000, kill => true, error_logger => false}}]),
    receive
        {'DOWN', Ref, process, Pid, {concluded, Next}} -> Next;
        {'DOWN', Ref, process, Pid, _} -> Value
    after Limit ->
        exit(Pid, kill),
        receive {'DOWN', Ref, process, Pid, _} -> Value end
    end.
