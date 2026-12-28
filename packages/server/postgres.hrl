%% A public projection is in the same INSERT as its authenticated source.
%% Recompute it from the opened frame on every read, audit and rotation.
-ifdef(AIV_PROJECTED).
-define(AIV_COLUMNS, "request_id, entity_key, revision, frame, visible").
-define(AIV_LATEST, "latest.request_id, latest.entity_key, latest.revision, latest.frame, latest.visible").
-define(AIV_VALUES, "VALUES ($1,$2,$3,$4,$5)").
-define(AIV_SIZE, "pg_catalog.octet_length(frame)+pg_catalog.octet_length(visible)").

pg_projection(#{<<"value">> := Value}) ->
    Pairs = [{K, maps:get(K, Value)} || K <- ?AIV_PROJECTED],
    iolist_to_binary(json:encode_key_value_list(Pairs, fun json:encode_value/2)).
pg_parameters(Seal, Command, Bytes) ->
    seal_frame(Seal, 0, Command, Bytes) ++ [pg_projection(Command)].
pg_auth_frame(Seal, [I,K,V,F,Visible]) ->
    {Command, _} = Pair = open_frame(Seal, 0, [I,K,V,F]),
    Visible = pg_projection(Command),
    Pair.
-else.
-define(AIV_COLUMNS, "request_id, entity_key, revision, frame").
-define(AIV_LATEST, "latest.request_id, latest.entity_key, latest.revision, latest.frame").
-define(AIV_VALUES, "VALUES ($1,$2,$3,$4)").
-define(AIV_SIZE, "pg_catalog.octet_length(frame)").
pg_parameters(Seal, Command, Bytes) -> seal_frame(Seal, 0, Command, Bytes).
pg_auth_frame(Seal, Frame) -> open_frame(Seal, 0, Frame).
-endif.

%% A checked transaction uses one approved PostgreSQL namespace per pool.
%% The service only reads its contract and reads/appends encrypted frames.
pg_namespace(Name) ->
    Ns = unicode:characters_to_binary(Name),
    match = re:run(Ns, <<"\\A[a-z][a-z0-9_]{0,40}\\z">>, [{capture, none}]),
    Ns.

pg_schema(Ns) -> <<"aiv_tx_", Ns/binary>>.
-ifdef(AIV_SHARDS).
%% Only administrative entry points accept a single target. The serving
%% path opens the complete set compiled into the storage contract.
pg_keys(Ns, Policy) ->
    shard_keys(Ns, Policy, list_to_binary(os:getenv("AIV_SHARD"))).
pg_open(Name) -> shard_open(pg_namespace(Name)).
-else.
pg_keys(Ns, Policy) -> seal_keys(<<"postgres", Ns/binary>>, Policy).

pg_open(Name) ->
    Ns = pg_namespace(Name),
    Pool = pg_connect("AIV_DATABASE_URL"),
    {ok, Storage} = pg_transaction(Pool, fun(Conn) -> pg_begin(Conn, Ns) end, [{timeout, 5000}]),
    {postgres, pg_requests(Pool, Storage), Storage}.
-endif.

pg_connect(Env) -> pg_connect(Env, Env =:= "AIV_DATABASE_URL").

pg_connect(Env, Service) ->
    ok = logger:set_primary_config(level, none),
    Options = pg_options(Env),
    {_, _, _, Role} = aiv_storage(),
    Login = proplists:get_value(username, Options),
    true = (Login =:= Role) =:= Service,
    pg_driver(Options).

%% The handle contains no credentials. Each fixed slot owns its socket even
%% during a checkout. Only a fresh lease lets the borrowing process use it.
pg_driver(Options) ->
    Size = proplists:get_value(pool_size, Options, 4),
    true = is_integer(Size) andalso Size > 0 andalso Size =< 64,
    Parent = self(),
    Pool = spawn_link(fun() ->
        process_flag(sensitive, true),
        process_flag(trap_exit, true),
        Owner = monitor(process, Parent),
        Idle = [pg_slot(Options) || _ <- lists:seq(1, Size)],
        pg_pool(Owner, Options, Idle, #{}, [])
    end),
    {aiv_pg, Pool, proplists:get_value(timeout, Options, 5000)}.

%% Keep the callback, process dictionary, private ETS tables and exceptions
%% in the caller. Only an acknowledged COMMIT can return a successful value.
%% A throw is a refusal of the caller, such as a record that is not for this person. The
%% connection is as good as before, and a new one would cost a login for each refusal. So only
%% an acknowledged ROLLBACK gives it back. Every other failure throws it away.
pg_transaction(Pool, Fun, [{timeout, Timeout}]) ->
    Ended = pg_borrow(Pool, Timeout, fun(Conn) ->
        _ = pg_execute(Conn, <<"aiv_begin">>, <<"BEGIN">>, [], more),
        try Fun(Conn) of
            Result ->
                _ = pg_execute(Conn, <<"aiv_commit">>, <<"COMMIT">>, [], done),
                {ok, Result}
        catch throw:Refusal:Stack ->
            try pg_execute(Conn, <<"aiv_rollback">>, <<"ROLLBACK">>, [], done) of
                _ -> {refused, Refusal, Stack}
            catch _:_ -> erlang:raise(throw, Refusal, Stack) end
        end
    end),
    case Ended of
        {ok, _} -> Ended;
        {refused, Reason, Trace} -> erlang:raise(throw, Reason, Trace)
    end.

%% Parse this text on every use. Operator commands take this way: most of
%% their statements run once, and their arrays need a plan for their size.
pg_query(Conn, Sql, Params) -> pg_run(Conn, none, Sql, Params).

%% Prepare this text once on each connection. Use it for the statements that
%% requests repeat. The name only labels the statement in PostgreSQL.
pg_cached(Conn, Name, Sql, Params) -> pg_run(Conn, Name, Sql, Params).

%% Standalone reads and dispatch writes borrow a single autocommit statement.
pg_run(_, _, Sql, _) when Sql =:= <<"BEGIN">>; Sql =:= <<"COMMIT">>; Sql =:= <<"ROLLBACK">> ->
    error(aiv_pg_query_failed);
pg_run({aiv_pg, _, Timeout} = Pool, Name, Sql, Params) ->
    pg_borrow(Pool, Timeout, fun(Conn) -> pg_execute(Conn, Name, Sql, Params, done) end);
pg_run(Conn, Name, Sql, Params) -> pg_execute(Conn, Name, Sql, Params, more).

pg_borrow({aiv_pg, Pool, _}, Timeout, Fun) ->
    Now = erlang:monotonic_time(millisecond),
    Deadline = case Timeout of
        infinity -> infinity;
        T when is_integer(T), T > 0 -> Now + T
    end,
    Wait = min(Timeout, 5000),
    Ref = make_ref(),
    try
        {ok, Worker} = pg_call(Pool, {take, Ref, Now + Wait, Deadline}, Wait),
        Value = Fun({pg_lease, Worker, Ref, Deadline}),
        Pool ! {release, Worker, Ref},
        Value
    catch Class:Reason:Stack ->
        %% Also cancels a late checkout. Never put a failed transaction
        %% back in circulation, even when the outcome of COMMIT is unknown.
        Pool ! {discard, Ref},
        erlang:raise(Class, Reason, Stack)
    end.

pg_execute({pg_lease, Worker, Ref, Deadline}, Name, Sql, Params, Mode) ->
    Wait = case Deadline of
        infinity -> 60000;
        _ -> Deadline - erlang:monotonic_time(millisecond)
    end,
    pg_call(Worker, {run, Ref, Name, Sql, Params, Mode}, Wait).

pg_call(Pid, Request, Wait) when Wait > 0 ->
    try gen_server:call(Pid, Request, Wait) of
        failed -> error(aiv_pg_query_failed);
        Value -> Value
    catch exit:_ -> error(aiv_pg_query_failed) end;
pg_call(_, _, _) -> error(aiv_pg_query_failed).

%% Bound both the FIFO and time spent in it. The pool monitors borrowers
%% independently of socket I/O, including a worker blocked in recv.
pg_pool(Owner, Options, [Worker|Idle] = Slots, Busy,
        [{{Pid, _} = From, Ref, Until, Deadline}|Rest]) ->
    Now = erlang:monotonic_time(millisecond),
    case Now < Until andalso is_process_alive(Pid) of
        false ->
            gen_server:reply(From, failed),
            pg_pool(Owner, Options, Slots, Busy, Rest);
        true ->
            Monitor = monitor(process, Pid),
            Timer = case Deadline of
                infinity -> none;
                _ -> erlang:send_after(Deadline - Now, self(), {discard, Ref})
            end,
            Worker ! {take, From, Ref, Deadline},
            pg_pool(Owner, Options, Idle, Busy#{Worker => {Ref, Monitor, Timer}}, Rest)
    end;
pg_pool(Owner, Options, Idle, Busy, Queue) ->
    receive
        {'DOWN', Owner, process, _, _} -> exit(shutdown);
        {'$gen_call', {Pid, _} = From, {take, Ref, Until, Deadline}}
          when is_pid(Pid), node(Pid) =:= node(), is_reference(Ref) ->
            case length(Queue) < 64 of
                true -> pg_pool(Owner, Options, Idle, Busy, Queue ++ [{From, Ref, Until, Deadline}]);
                false ->
                    gen_server:reply(From, failed),
                    pg_pool(Owner, Options, Idle, Busy, Queue)
            end;
        {release, Worker, Ref} when is_reference(Ref), is_map_key(Worker, Busy),
                                    element(1, map_get(Worker, Busy)) =:= Ref ->
            pg_pool(Owner, Options, [Worker|Idle], pg_forget(Worker, Busy), Queue);
        {discard, Ref} ->
            pg_pool(Owner, Options, Idle, pg_discard(Ref, Busy), lists:keydelete(Ref, 2, Queue));
        {'DOWN', Monitor, process, _, _} ->
            pg_pool(Owner, Options, Idle, pg_discard(Monitor, Busy), Queue);
        {'EXIT', Worker, _} ->
            case is_map_key(Worker, Busy) orelse lists:member(Worker, Idle) of
                true ->
                    Next = [pg_slot(Options) | lists:delete(Worker, Idle)],
                    pg_pool(Owner, Options, Next, pg_forget(Worker, Busy), Queue);
                false -> pg_pool(Owner, Options, Idle, Busy, Queue)
            end;
        _ -> pg_pool(Owner, Options, Idle, Busy, Queue)
    end.

pg_discard(Key, Busy) ->
    maps:map(fun(Worker, {Ref, Monitor, Timer} = Entry) ->
        case Key =:= Ref orelse Key =:= Monitor of
            true ->
                exit(Worker, kill),
                {discarding, Monitor, Timer};
            false -> Entry
        end
    end, Busy).

pg_forget(Worker, Busy) ->
    case maps:take(Worker, Busy) of
        error -> Busy;
        {{_, Monitor, Timer}, Rest} ->
            demonitor(Monitor, [flush]),
            case Timer of none -> ok; _ -> erlang:cancel_timer(Timer) end,
            Rest
    end.

pg_slot(Options) ->
    spawn_link(fun() ->
        process_flag(sensitive, true),
        try pg_idle(Options, none) catch _:_ -> exit(normal) end
    end).

pg_idle(Options, Previous) ->
    receive
        {take, {Pid, _} = From, Ref, Deadline} ->
            %% The first query monitors this worker directly, so an open
            %% failure wakes the borrower even if no socket ever existed.
            gen_server:reply(From, {ok, self()}),
            {Conn, Known} = pg_socket(Previous, Options, Deadline),
            pg_serve(Options, Conn, Known, Pid, Ref);
        {'$gen_call', From, _} ->
            gen_server:reply(From, failed),
            pg_idle(Options, Previous)
    end.

%% Only probe a passive socket before the first statement of a new lease.
%% A closed socket or unexpected pending data requires a new connection.
%% Once a statement starts there is no reconnect or retry. The prepared
%% statements belong to the connection, so a new one starts without any.
pg_socket(none, Options, Deadline) -> {aiv_pg_open(Options, Deadline), #{}};
pg_socket({{Transport, Socket, _} = Conn, Known}, Options, Deadline) ->
    case Transport:recv(Socket, 0, 0) of
        {error, timeout} -> {setelement(3, Conn, Deadline), Known};
        _ ->
            aiv_pg_close(Conn),
            pg_socket(none, Options, Deadline)
    end.

pg_serve(Options, Conn, Known, Pid, Ref) ->
    receive
        {'$gen_call', {Pid, _} = From, {run, Ref, Name, Sql, Params, Mode}} ->
            {Result, Next} = case proplists:get_value(statement_limit, Options) of
                undefined -> aiv_pg_query(Conn, Known, Name, Sql, Params);
                Limit -> pg_limited(Limit, Conn, Known, Name, Sql, Params)
            end,

            gen_server:reply(From, Result),
            case Mode of
                done -> pg_idle(Options, {Conn, Next});
                more -> pg_serve(Options, Conn, Next, Pid, Ref)
            end;
        {'$gen_call', From, _} ->
            gen_server:reply(From, failed),
            pg_serve(Options, Conn, Known, Pid, Ref)
    end.

%% PostgreSQL ends a statement of this connection Limit milliseconds after it
%% arrives. Send one that could write only while more than that is left for the
%% answer. So this side never gives up while the statement can still commit. The
%% margin is for the network and for the write of the commit.
%% Preparing changes nothing. It can take a while, so look again after it.
-define(AIV_PG_MARGIN, 1000).
pg_limited(Limit, Conn, Known, Name, Sql, Params) ->
    ok = pg_time_for(Limit, Conn),
    case Known of
        #{Sql := _} -> aiv_pg_query(Conn, Known, Name, Sql, Params);
        _ ->
            <<_, _/binary>> = Stored = aiv_pg_query_name(Known, Name, Sql),
            Ready = Known#{Sql => {Stored, aiv_pg_query_parse(Conn, Stored, Sql)}},
            ok = pg_time_for(Limit, Conn),
            aiv_pg_query(Conn, Ready, Name, Sql, Params)
    end.

pg_time_for(Limit, {_, _, Deadline}) ->
    true = Deadline - erlang:monotonic_time(millisecond) > Limit + ?AIV_PG_MARGIN,
    ok.

%% Only literal loopback endpoints work without a trust file. With one,
%% every pool connection (including reconnects) verifies its DNS name.
pg_transport(Host, false) when Host =:= <<"localhost">>; Host =:= <<"127.0.0.1">> ->
    [{hostname, <<"127.0.0.1">>}];
pg_transport(Host, Path) when is_list(Path), byte_size(Host) =< 253 ->
    absolute = filename:pathtype(Path),
    Labels = binary:split(Host, <<".">>, [global]),
    lists:foreach(fun(Label) ->
        match = re:run(Label, <<"\\A[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\\z">>, [{capture, none}])
    end, Labels),
    <<First, _/binary>> = lists:last(Labels),
    true = First >= $a andalso First =< $z,
    %% Keep a snapshot of the deployment roots for the pool lifetime.
    true = filelib:is_regular(Path),
    {ok, Pem} = file:read_file(Path),
    [_|_] = Roots = lists:map(fun({'Certificate', Der, not_encrypted}) ->
        _ = public_key:pkix_decode_cert(Der, otp),
        Der
    end, public_key:pem_decode(Pem)),
    {ok, _} = application:ensure_all_started(ssl),
    Address = case Host of <<"localhost">> -> <<"127.0.0.1">>; _ -> Host end,
    [{hostname, Address},
     {ssl, [{verify, verify_peer}, {server_name_indication, binary_to_list(Host)},
            {cacerts, Roots}, {log_level, none} | aiv_pg_key_exchange(os:getenv("AIV_PG_KEY_EXCHANGE"))]}].

%% Never silently downgrade or discard URL parameters.
pg_options(Env) ->
    Url = unicode:characters_to_binary(os:getenv(Env)),
    #{scheme := Scheme, host := Host, userinfo := Info, path := <<"/", Database/binary>>} =
        Parts = uri_string:parse(Url),
    true = Scheme =:= <<"postgresql">> orelse Scheme =:= <<"postgres">>,
    false = maps:is_key(query, Parts) orelse maps:is_key(fragment, Parts),
    Port = maps:get(port, Parts, 5432),
    true = is_integer(Port) andalso Port > 0 andalso Port =< 65535,
    [User | Rest] = binary:split(Info, <<":">>),
    true = byte_size(User) > 0 andalso byte_size(Database) > 0,
    Password = case Rest of [] -> <<>>; [P] -> uri_string:percent_decode(P) end,
    pg_transport(Host, os:getenv("AIV_PG_CA_FILE")) ++
    [{variable, Env}, {port, Port}, {database, uri_string:percent_decode(Database)},
     {username, uri_string:percent_decode(User)}, {password, Password},
     {parameters, [{search_path, <<"pg_catalog,pg_temp">>},
                   {default_transaction_isolation, <<"read committed">>},
                   {synchronous_commit, <<"on">>}]},
     {pool_size, 4}, {connect_timeout, 3000}, {timeout, 5000}].

%% The wire client binds values to the checked statement on every call.

pg_binding(#{cipher := Cipher, key_id := KeyId, proof := Proof} = Seal) ->
    [maps:get(contract_shape, Seal, aiv_contract_shape()), Cipher, KeyId, Proof].

%% The pool configures durability and default isolation on every connection,
%% including reconnects. Verify the effective settings in the same round trip.
pg_contract_fields() ->
    <<"CURRENT_USER::text, SESSION_USER::text, "
      "pg_catalog.current_setting('transaction_isolation'), "
      "pg_catalog.current_setting('synchronous_commit'), shape, cipher, key_id, proof">>.

pg_check_binding(Seal, Isolation, [Role, Role, Isolation, <<"on">>, Shape, Cipher, Id, Proof | Rest]) ->
    [Shape, Cipher, Id, Proof] = pg_binding(Seal),
    {Role, Rest}.

-ifdef(AIV_SHARDS).
-define(AIV_PRIMARY, " AND NOT pg_catalog.pg_is_in_recovery()").
-else.
-define(AIV_PRIMARY, "").
-endif.

pg_contract(Conn, Schema, Seal, Isolation) ->
    #{rows := [Row]} = pg_cached(Conn, <<"aiv_contract">>, <<
        "SELECT ", (pg_contract_fields())/binary, " "
        "FROM ", Schema/binary, ".contract WHERE singleton" ?AIV_PRIMARY
    >>, []),
    {Role, []} = pg_check_binding(Seal, Isolation, Row),
    Role.

pg_audit(Conn, Ns) -> pg_check_policy(Conn, pg_policy_query(Ns)).

pg_check_policy(Conn, Policy) ->
    pg_query(Conn, <<"SET LOCAL search_path = pg_catalog, pg_temp">>, []),
    pg_query(Conn, <<"SET LOCAL quote_all_identifiers = off">>, []),
    pg_query(Conn, <<"SET LOCAL row_security = on">>, []),
    #{rows := [[true]]} = pg_query(Conn, Policy, []),
    ok.

pg_start(Conn, Ns, {Schema, _} = Storage) ->
    pg_snapshot(Conn, Schema),
    pg_audit(Conn, Ns),
    pg_service(Conn, Storage, <<"repeatable read">>).

%% The namespace says where its people are. Its policy and its keys follow.
pg_begin(Conn, Ns) ->
    pg_snapshot(Conn, pg_schema(Ns)),
    {_, Seal} = Storage = pg_storage(Conn, Ns),
    pg_check_policy(Conn, pg_policy(Ns, Seal)),
    pg_service(Conn, Storage, <<"repeatable read">>),
    Storage.

pg_snapshot(Conn, Schema) ->
    pg_query(Conn, <<"SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY">>, []),
    pg_query(Conn, <<
        "LOCK TABLE ", Schema/binary, ".contract, ", Schema/binary, ".ledger IN ACCESS SHARE MODE"
    >>, []).

%% A write can span multiple snapshots. Acquire the lock before checking
%% the contract and keep it through commit so migration cannot interleave.
pg_authorize(Conn, {Schema, _} = Storage) ->
    pg_cached(Conn, <<"aiv_contract_lock">>, <<"LOCK TABLE ", Schema/binary, ".contract IN ACCESS SHARE MODE">>, []),
    pg_service(Conn, Storage, <<"read committed">>).

-ifdef(AIV_GATED).
%% Wait for any operator first, then read the current grant in a fresh
%% READ COMMITTED snapshot. Keep the lock until the outer transaction ends.
pg_authorize(Conn, {Schema, Seal}, Fingerprint) ->
    <<"aiv_tx_",Ns/binary>> = Schema,
    {Digest,Authority} = case Fingerprint of
        {issuer,Id,_,Hash} ->
            %% Enforce the budget on the primary, even when the caller
            %% disappears. Issuer changes take the exclusive counterpart.
            pg_cached(Conn, <<"aiv_total_time">>, <<"SET LOCAL transaction_timeout = '2s'">>, []),
            pg_cached(Conn, <<"aiv_statement_time">>, <<"SET LOCAL statement_timeout = '1500ms'">>, []),
            pg_cached(Conn, <<"aiv_issuer_lock">>, <<"SELECT pg_catalog.pg_advisory_xact_lock_shared("
                             "1095325210,pg_catalog.hashtext($1))">>,[Ns]),
            {Hash,Id};
        Hash -> {Hash,nil}
    end,
    pg_cached(Conn, <<"aiv_contract_lock">>, <<"LOCK TABLE ", Schema/binary, ".contract IN ACCESS SHARE MODE">>, []),
    #{rows := [Row]} = pg_cached(Conn, <<"aiv_grant">>, <<
        "SELECT ", (pg_contract_fields())/binary, ", grant_epoch, grant_digest, "
        "(SELECT CASE WHEN marker LIKE 'aiv/issuer/1/%' AND owner_matches "
        "THEN pg_catalog.substr(marker,14) "
        "WHEN registered OR marker LIKE 'aiv/issuer/1/%' THEN '' END FROM "
        "(SELECT pg_catalog.obj_description(l.oid,'pg_namespace') AS marker, "
        "i.oid IS NOT NULL AS registered, i.nspowner=l.nspowner AS owner_matches "
        "FROM pg_catalog.pg_namespace l LEFT JOIN pg_catalog.pg_namespace i "
        "ON i.nspname=$2 WHERE l.nspname=$1) AS binding) "
        "FROM ", Schema/binary, ".contract WHERE singleton" ?AIV_PRIMARY
    >>, [Schema,<<"aiv_issuer_",Ns/binary>>]),
    {_, _, _, Role} = aiv_storage(),
    {Role, [Epoch,Active,Authority]} = pg_check_binding(Seal, <<"read committed">>, Row),
    case Active of
        <<>> -> throw(aiv_denied);
        Digest when is_integer(Epoch), Epoch > 0 -> {ok, Epoch};
        _ -> throw(aiv_stale_directory)
    end.
-endif.

pg_service(Conn, {Schema, Seal}, Isolation) ->
    {_, _, _, Role} = aiv_storage(),
    Role = pg_contract(Conn, Schema, Seal, Isolation),
    ok.

pg_verify(Ns) ->
    Schema = pg_schema(Ns),
    Pool = pg_connect("AIV_DATABASE_URL"),
    {ok, Count} = pg_transaction(Pool, fun(Conn) ->
        {Schema, Seal} = Storage = pg_begin(Conn, Ns),
        Bad = people_verify(Conn, Storage),
        N = people_records(Conn, Schema, [Seal], Bad, fun() ->
            pg_cursor(Conn, Schema),
            pg_walk(Conn, Seal, fun(_, _, _) -> ok end)
        end),
        pg_count(Conn, Schema, N)
    end, [{timeout, infinity}]),
    Count.

pg_count(Conn, Schema, N) ->
    #{rows := [[N]]} = pg_query(Conn, <<
        "SELECT count(*) FROM ", Schema/binary, ".ledger"
    >>, []),
    N.

%% Acquire both classes in fixed order. Only a truncated keyed index is used
%% for lock routing. A lock collision delays unrelated work. Lookups use all
%% 32 bytes and compare the authenticated original identifiers as well.
pg_prior(Conn, {Schema, Seal}, Id, Key) ->
    <<IdLock:32/signed, _/binary>> = Request = seal_index(Seal, <<"request">>, Id),
    <<KeyLock:32/signed, _/binary>> = seal_index(Seal, <<"entity">>, Key),
    %% The second lock consumes the row produced by the first. Keep the
    %% lookup in a separate statement so it sees commits made while waiting.
    pg_cached(Conn, <<"aiv_lock_both">>, <<
        "WITH request_lock AS MATERIALIZED ("
        "SELECT pg_catalog.pg_advisory_xact_lock(1095325201, $1), $2::integer AS key_lock) "
        "SELECT pg_catalog.pg_advisory_xact_lock(1095325202, key_lock) FROM request_lock"
    >>, [IdLock, KeyLock]),
    case pg_load(Conn, Seal, <<"aiv_by_id">>, <<
        "SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
        ".ledger WHERE request_id=$1"
    >>, [Request]) of
        none -> none;
        #{<<"id">> := Id} = Command -> Command
    end.

-ifdef(AIV_WEB).
pg_revision(Key, V, {postgres, Conn, {Schema, Seal}}) ->
    Entity = seal_index(Seal, <<"entity">>, Key),
    Command = pg_load(Conn, Seal, <<"aiv_edit_revision">>, <<
        "SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
        ".ledger WHERE entity_key=$1 AND revision=$2"
    >>, [Entity, V]),
    {V, AtVersion} = pg_value(Key, Command),
    AtVersion.
-endif.

pg_latest(Schema) ->
    <<"SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
      ".ledger WHERE entity_key=$1 ORDER BY revision DESC LIMIT 1">>.

%% Standalone reads use one SELECT and one snapshot for both the contract
%% and the latest frame. A missing contract yields no row and fails closed.
%% Only an authenticated contract with no matching entity yields version 0.
pg_read(Pool, {Schema, Seal}, Key) ->
    Entity = seal_index(Seal, <<"entity">>, Key),
    #{rows := [Row]} = pg_cached(Pool, <<"aiv_read">>, <<
        "SELECT ", (pg_contract_fields())/binary, ", "
        ?AIV_LATEST " "
        "FROM ", Schema/binary, ".contract LEFT JOIN LATERAL (",
        (pg_latest(Schema))/binary, ") AS latest ON true WHERE singleton"
    >>, [Entity]),
    {_, _, _, Role} = aiv_storage(),
    {Role, Frame} = pg_check_binding(Seal, <<"read committed">>, Row),
    case Frame of
        [nil, nil, nil, nil | _] -> {0, #{}};
        _ ->
            {Command, _} = pg_auth_frame(Seal, Frame),
            pg_value(Key, Command)
    end.

-ifdef(AIV_RECORD_HOST).
%% One bounded lookup after the request and parent locks. Keep missing
%% children in their original positions. Only keyed indexes go to SQL.
pg_record_rows(Keys, {postgres, Conn, {Schema, Seal}}) when length(Keys) =< 10 ->
    Indexes = [seal_index(Seal, <<"entity">>, Key) || Key <- Keys],
    #{rows := Rows} = pg_cached(Conn, <<"aiv_record_rows">>, <<
        "SELECT g.ord, " ?AIV_LATEST " FROM pg_catalog.unnest($1::bytea[]) "
        "WITH ORDINALITY AS g(hash,ord) LEFT JOIN LATERAL (SELECT " ?AIV_COLUMNS
        " FROM ", Schema/binary, ".ledger WHERE entity_key=g.hash "
        "ORDER BY revision DESC LIMIT 1) AS latest ON true ORDER BY g.ord"
    >>, [Indexes]),
    lists:zipwith(fun({Ord,Key},[Slot|Frame]) ->
        Ord = Slot,
        {Key,Frame}
    end,lists:enumerate(Keys),Rows).

%% Decrypt only the next value. The other frames can stay sealed while
%% this rule runs, especially when small inputs update large documents.
pg_record_value({_,[nil|Rest]},_) ->
    true = lists:all(fun(X) -> X =:= nil end,Rest),
    {0,#{}};
pg_record_value({Key,Frame},{postgres,_,{_,Seal}}) ->
    {Command,_} = pg_auth_frame(Seal,Frame),
    pg_value(Key,Command).
-endif.

pg_current_command(Conn, {Schema, Seal}, Key) ->
    Entity = seal_index(Seal, <<"entity">>, Key),
    pg_load(Conn, Seal, <<"aiv_by_key">>, pg_latest(Schema), [Entity]).

pg_row(Conn, Storage, Key) ->
    pg_value(Key, pg_current_command(Conn, Storage, Key)).

pg_value(_, none) -> {0, #{}};
pg_value(Key, #{<<"key">> := Key, <<"version">> := V, <<"value">> := Value}) -> {V + 1, Value}.

pg_load(Conn, Seal, Name, Sql, Params) ->
    case pg_cached(Conn, Name, Sql, Params) of
        #{rows := []} -> none;
        #{rows := [Row]} ->
            {Command, _} = pg_auth_frame(Seal, Row),
            Command
    end.

pg_insert(Conn, {Schema, Seal}, Command, Bytes) ->
    #{num_rows := 1} = pg_cached(Conn, <<"aiv_insert">>, <<
        "INSERT INTO ", Schema/binary, ".ledger(" ?AIV_COLUMNS ") "
        ?AIV_VALUES
    >>, pg_parameters(Seal, Command, Bytes)),
    ok.

%% Administrative path. DDL for a new namespace, history conversion, index
%% changes and the contract are committed together or rolled back together.
pg_migrate(Ns, Operation) ->
    Schema = pg_schema(Ns),
    Pool = pg_connect("AIV_ADMIN_DATABASE_URL"),
    {ok, Count} = pg_transaction(Pool, fun(Conn) ->
        pg_query(Conn, <<"SET TRANSACTION ISOLATION LEVEL READ COMMITTED">>, []),
        pg_query(Conn, <<"SET LOCAL synchronous_commit = on">>, []),
        pg_query(Conn, <<"SET LOCAL lock_timeout = '5s'">>, []),
        pg_query(Conn, <<
            "SELECT pg_catalog.pg_advisory_xact_lock(1095325200, pg_catalog.hashtext($1))"
        >>, [Ns]),
        #{rows := [[Admin, Admin]]} =
            pg_query(Conn, <<"SELECT CURRENT_USER::text, SESSION_USER::text">>, []),
        {_, _, _, Role} = aiv_storage(),
        true = Admin =/= Role,
        {_, New} = pg_storage(Conn, Ns),
        N = case Operation of
            {rotate, Policy} -> pg_rotate(Conn, Ns, Schema, pg_old_keys(New, Ns, Policy), New);
            import -> pg_import(Conn, Ns, Schema, New)
        end,
        Admin = pg_contract(Conn, Schema, New, <<"read committed">>),
        pg_count(Conn, Schema, N)
    end, [{timeout, infinity}]),
    Count.

pg_rotate(Conn, Ns, Schema, Old, New) ->
    true = maps:with([cipher, key_id], Old) =/= maps:with([cipher, key_id], New),
    pg_query(Conn, <<
        "LOCK TABLE ", Schema/binary, ".contract, ", Schema/binary, ".ledger",
        (iolist_to_binary(people_tables(Schema, New)))/binary, " IN ACCESS EXCLUSIVE MODE"
    >>, []),
    pg_check_policy(Conn, pg_policy(Ns, New)),
    pg_contract(Conn, Schema, Old, <<"read committed">>),
    %% Each batch finds its rows by an index or by their place. Another join would read
    %% the whole table for every batch. What follows the batches joins nothing.
    pg_query(Conn, <<"SET LOCAL enable_hashjoin = off">>, []),
    pg_query(Conn, <<"SET LOCAL enable_mergejoin = off">>, []),
    Bad = people_rotate(Conn, Schema, Old, New),
    N = people_records(Conn, Schema, [Old, New], Bad, fun() ->
        pg_sized_cursor(Conn, <<?AIV_COLUMNS>>, <<?AIV_SIZE>>, <<Schema/binary, ".ledger">>, []),
        pg_convert(Conn, Schema, Old, New)
    end),
    #{num_rows := 1} = pg_query(Conn, <<
        "UPDATE ", Schema/binary, ".contract SET shape=$1, cipher=$2, key_id=$3, proof=$4 "
        "WHERE singleton"
    >>, pg_binding(New)),
    N.

pg_cursor(Conn, Schema) ->
    pg_query(Conn, <<
        "DECLARE aiv_history NO SCROLL CURSOR FOR "
        "SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
        ".ledger ORDER BY entity_key, revision"
    >>, []).

%% Explicit offline import only. Stop dev.12 processes and retire their
%% credentials first. Retain a shape tombstone to reject old binary restarts.
pg_import(Conn, Ns, Schema, New) ->
    pg_query(Conn, <<"SELECT pg_catalog.pg_advisory_xact_lock(1095325200, 0)">>, []),
    pg_query(Conn, <<
        "LOCK TABLE public.aiv_contract_v1, public.aiv_ledger_v1 IN ACCESS EXCLUSIVE MODE"
    >>, []),
    pg_legacy_tables(Conn),
    Shape = aiv_shape(),
    #{rows := [[Shape]]} = pg_query(Conn, <<
        "SELECT shape FROM public.aiv_contract_v1 WHERE namespace=$1"
    >>, [Ns]),
    %% Only the compiler supplies DDL. SQL is never taken from stdin or a client.
    [Insert, Audit | Ddl] = lists:reverse(pg_import_sql(Ns)),
    lists:foreach(fun(Sql) -> pg_query(Conn, Sql, []) end, lists:reverse(Ddl)),
    #{rows := [[true]]} = pg_query(Conn, Audit, []),
    #{num_rows := 1} = pg_query(Conn, Insert, pg_binding(New)),
    pg_sized_cursor(Conn, <<"request_id, entity_key, revision, frame, checksum">>,
                    <<"pg_catalog.octet_length(frame)">>,
                    <<"public.aiv_ledger_v1 WHERE namespace=$1">>, [Ns]),
    N = pg_convert(Conn, Schema, legacy, New),
    #{num_rows := N} = pg_query(Conn, <<
        "DELETE FROM public.aiv_ledger_v1 WHERE namespace=$1"
    >>, [Ns]),
    #{rows := [[<<"aiv-retired">>]]} = pg_query(Conn, <<
        "UPDATE public.aiv_contract_v1 SET shape='aiv-retired' WHERE namespace=$1 RETURNING shape"
    >>, [Ns]),
    #{rows := [[0]]} = pg_query(Conn, <<
        "SELECT count(*) FROM public.aiv_ledger_v1 WHERE namespace=$1"
    >>, [Ns]),
    N.

%% Refuse legacy relations that can silently filter history or run user
%% triggers on the administrative connection. The dev.12 foreign key uses
%% internal triggers. A CRC only checks consistency of the trusted source.
pg_legacy_tables(Conn) ->
    #{rows := [[true]]} = pg_query(Conn, <<
        "SELECT count(*)=2 AND bool_and("
        " c.relkind='r' AND NOT c.relrowsecurity AND NOT c.relhasrules"
        " AND NOT EXISTS (SELECT FROM pg_trigger t WHERE t.tgrelid=c.oid AND NOT t.tgisinternal)"
        " AND NOT EXISTS (SELECT FROM pg_inherits i WHERE c.oid IN (i.inhparent,i.inhrelid))"
        " AND (SELECT array_agg(a.attname::text || ':' || format_type(a.atttypid,a.atttypmod)"
        "                       ORDER BY a.attname) FROM pg_attribute a"
        "      WHERE a.attrelid=c.oid AND a.attnum>0) = CASE c.relname"
        "    WHEN 'aiv_contract_v1' THEN ARRAY['namespace:text','shape:text']"
        "    ELSE ARRAY['checksum:bigint','entity_key:text','frame:bytea','namespace:text',"
        "               'request_id:text','revision:bigint'] END)"
        " FROM pg_class c WHERE c.oid IN"
        " ('public.aiv_contract_v1'::regclass,'public.aiv_ledger_v1'::regclass)"
    >>, []),
    ok.

%% One cursor over the rows, and one that tells their sizes in the same order. A
%% size does not read the frame. The caller holds the table, so both see the same.
pg_sized_cursor(Conn, Columns, Size, From, Params) ->
    lists:foreach(fun({Name, Fields}) ->
        pg_query(Conn, <<
            "DECLARE ", Name/binary, " NO SCROLL CURSOR FOR "
            "SELECT ", Fields/binary, " FROM ", From/binary, " ORDER BY entity_key, revision"
        >>, Params)
    end, [{<<"aiv_history">>, Columns}, {<<"aiv_sizes">>, Size}]).

%% The cursors see the original rows even as their indexes are replaced. One
%% statement replaces a batch. It ends with the number of rows or with their size,
%% so that rows of the largest size need no more memory than small ones. Reject
%% gaps and verify each record returned by PostgreSQL against the original bytes.
-define(AIV_CONVERT_ROWS, 1000).
-define(AIV_CONVERT_BYTES, 4194304).
pg_convert(Conn, Schema, Old, New) ->
    Count = pg_convert(Conn, Schema, Old, New, [], {none, 0, 0}),
    pg_query(Conn, <<"CLOSE aiv_history">>, []),
    pg_query(Conn, <<"CLOSE aiv_sizes">>, []),
    Count.

pg_convert(Conn, Schema, Old, New, [], {_, _, Count} = State) ->
    case pg_forward(Conn, <<"aiv_sizes">>, ?AIV_CONVERT_ROWS) of
        [] -> [] = pg_forward(Conn, <<"aiv_history">>, 1), Count;
        Rows -> pg_convert(Conn, Schema, Old, New, [Size || [Size] <- Rows], State)
    end;
pg_convert(Conn, Schema, Old, New, Sizes, State) ->
    {Many, Rest} = pg_fitting(Sizes, 0, 0),
    Rows = pg_forward(Conn, <<"aiv_history">>, Many),
    Many = length(Rows),
    {Batch, Next} = lists:mapfoldl(fun([Id, Key, V | _] = Row, {LastKey, LastV, N}) ->
        V = case Key of LastKey -> LastV + 1; _ -> 1 end,
        {Command, Bytes} = pg_original(Old, Row),
        %% Keep the bytes only. A decoded record can take many times their space.
        {{Id, seal_frame(New, 0, Command, Bytes), Bytes}, {Key, V, N + 1}}
    end, State, Rows),
    #{rows := Saved, num_rows := Many} = pg_replace(Conn, Schema, Old, Batch),
    ByRequest = #{Request => Row || [Request | _] = Row <- Saved},
    lists:foreach(fun({_, [Request | _], Bytes}) ->
        {_, Bytes} = pg_auth_frame(New, maps:get(Request, ByRequest))
    end, Batch),
    pg_convert(Conn, Schema, Old, New, Rest, Next).

%% At least one row, because none is larger than a batch.
pg_fitting([Size | Rest], Many, Bytes) when Many =:= 0; Bytes + Size =< ?AIV_CONVERT_BYTES ->
    pg_fitting(Rest, Many + 1, Bytes + Size);
pg_fitting(Rest, Many, _) -> {Many, Rest}.

%% A full batch always has the same text, so the connection knows it.
pg_forward(Conn, Cursor, Many) ->
    Sql = <<"FETCH FORWARD ", (integer_to_binary(Many))/binary, " FROM ", Cursor/binary>>,
    #{rows := Rows} = case Many of
        ?AIV_CONVERT_ROWS -> pg_cached(Conn, Cursor, Sql, []);
        _ -> pg_query(Conn, Sql, [])
    end,
    Rows.

pg_walk(Conn, Old, Visit) ->
    Count = pg_batch(Conn, Old, Visit, {none, 0, 0}),
    pg_query(Conn, <<"CLOSE aiv_history">>, []),
    Count.

pg_batch(Conn, Old, Visit, {_, _, Count} = State) ->
    case pg_query(Conn, <<"FETCH FORWARD 16 FROM aiv_history">>, []) of
        #{rows := []} -> Count;
        #{rows := Rows} ->
            Next = lists:foldl(fun([Id, Key, V | _] = Row, {LastKey, LastV, N}) ->
                V = case Key of LastKey -> LastV + 1; _ -> 1 end,
                {Command, Bytes} = pg_original(Old, Row),
                ok = Visit(Id, Command, Bytes),
                {Key, V, N + 1}
            end, State, Rows),
            pg_batch(Conn, Old, Visit, Next)
    end.

pg_original(legacy, [Id, Key, Revision, Bytes, Checksum]) ->
    Checksum = erlang:crc32(Bytes),
    {write, Command} = parse(Bytes),
    #{<<"id">> := Id, <<"key">> := Key, <<"version">> := V} = Command,
    Revision = V + 1,
    {Command, Bytes};
pg_original(Old, Row) -> pg_auth_frame(Old, Row).

pg_replace(Conn, Schema, Old, Batch) ->
    Arrays = [[Id || {Id, _, _} <- Batch] |
              [[lists:nth(N, Params) || {_, Params, _} <- Batch] || N <- [1, 2, 3, 4]]],
    pg_replace_all(Conn, Schema, Old, Arrays).

pg_replace_all(Conn, Schema, legacy, [_ | Arrays]) ->
    pg_cached(Conn, <<"aiv_copy">>, <<
        "INSERT INTO ", Schema/binary, ".ledger(request_id, entity_key, revision, frame) "
        "SELECT * FROM ROWS FROM (unnest($1::bytea[]),unnest($2::bytea[]),unnest($3::bigint[]),"
        "unnest($4::bytea[])) AS x(request,entity,number,sealed) "
        "RETURNING request_id, entity_key, revision, frame"
    >>, Arrays);
pg_replace_all(Conn, Schema, _, Arrays) ->
    pg_cached(Conn, <<"aiv_rekey">>, <<
        "UPDATE ", Schema/binary, ".ledger AS t SET request_id=x.request, entity_key=x.entity, "
        "frame=x.sealed FROM ROWS FROM (unnest($1::bytea[]),unnest($2::bytea[]),unnest($3::bytea[]),"
        "unnest($4::bigint[]),unnest($5::bytea[])) AS x(was,request,entity,number,sealed) "
        "WHERE t.request_id=x.was AND t.revision=x.number RETURNING " ?AIV_COLUMNS
    >>, Arrays).
