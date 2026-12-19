%% Optional storage for a checked transaction, using the Postgrex BEAM driver.
%% No SQL, credentials, connection or write primitive crosses into Aiv code.
pg_open(Name) ->
    Namespace = unicode:characters_to_binary(Name),
    identifier(Namespace),
    Options = pg_options(),
    %% Keep stdout a machine protocol, even on a failed connection.
    {ok, _} = application:ensure_all_started(postgrex),
    ok = logger:set_primary_config(level, none),
    {ok, Pool} = 'Elixir.Postgrex':start_link(Options),
    Shape = aiv_shape(),
    {ok, ok} = 'Elixir.Postgrex':transaction(Pool, fun(Conn) ->
        %% Serialize startup DDL only. Votes never take this lock.
        pg_query(Conn, <<"SELECT pg_catalog.pg_advisory_xact_lock(1095325200, 0)">>, []),
        pg_query(Conn, <<
            "CREATE TABLE IF NOT EXISTS public.aiv_contract_v1 ("
            "namespace text COLLATE \"C\" PRIMARY KEY, shape text NOT NULL)"
        >>, []),
        pg_query(Conn, <<
            "CREATE TABLE IF NOT EXISTS public.aiv_ledger_v1 ("
            "namespace text COLLATE \"C\" NOT NULL REFERENCES public.aiv_contract_v1(namespace), "
            "request_id text COLLATE \"C\" NOT NULL, "
            "entity_key text COLLATE \"C\" NOT NULL, "
            "revision bigint NOT NULL CHECK (revision > 0), "
            "frame bytea NOT NULL CHECK (octet_length(frame) BETWEEN 1 AND 1048576), "
            "checksum bigint NOT NULL, "
            "PRIMARY KEY(namespace, request_id), "
            "UNIQUE(namespace, entity_key, revision))"
        >>, []),
        %% An existing namespace, including an empty one, cannot silently
        %% acquire a new shape. Refuse orphan history with no contract.
        pg_query(Conn, <<
            "INSERT INTO public.aiv_contract_v1(namespace, shape) "
            "SELECT $1, $2 WHERE NOT EXISTS "
            "(SELECT FROM public.aiv_ledger_v1 WHERE namespace=$1) ON CONFLICT DO NOTHING"
        >>, [Namespace, Shape]),
        #{rows := [[Shape]]} = pg_query(Conn, <<
            "SELECT shape FROM public.aiv_contract_v1 WHERE namespace=$1"
        >>, [Namespace]),
        ok
    end, [{timeout, 5000}]),
    {postgres, Pool, Namespace}.

%% Local test service. Never silently downgrade or discard URL parameters.
pg_options() ->
    Url = unicode:characters_to_binary(os:getenv("AIV_DATABASE_URL")),
    #{scheme := Scheme, host := Host, userinfo := Info, path := <<"/", Database/binary>>} =
        Parts = uri_string:parse(Url),
    true = Scheme =:= <<"postgresql">> orelse Scheme =:= <<"postgres">>,
    true = Host =:= <<"127.0.0.1">> orelse Host =:= <<"localhost">>,
    false = maps:is_key(query, Parts) orelse maps:is_key(fragment, Parts),
    Port = maps:get(port, Parts, 5432),
    true = is_integer(Port) andalso Port > 0 andalso Port =< 65535,
    [User | Rest] = binary:split(Info, <<":">>),
    true = byte_size(User) > 0 andalso byte_size(Database) > 0,
    Password = case Rest of [] -> <<>>; [P] -> uri_string:percent_decode(P) end,
    [{hostname, <<"127.0.0.1">>}, {port, Port}, {database, uri_string:percent_decode(Database)},
     {username, uri_string:percent_decode(User)}, {password, Password},
     {pool_size, 4}, {connect_timeout, 3000}, {timeout, 5000}].

pg_query(Conn, Sql, Params) ->
    {ok, Result} = 'Elixir.Postgrex':query(Conn, Sql, Params, []),
    Result.

%% Never use SQL text as a statement name. The two indexed reads share a
%% long prefix, and truncation can alias them on a reused connection.
pg_cached(Conn, Name, Sql, Params) ->
    {ok, Result} = 'Elixir.Postgrex':query(Conn, Sql, Params, [{cache_statement, Name}]),
    Result.

%% Acquire both classes in fixed order. Colliding hashes only serialize
%% unrelated work. Lookups and uniqueness use full, un-hashed identities.
pg_prior(Conn, Namespace, Id, Key) ->
    pg_query(Conn, <<"SET TRANSACTION ISOLATION LEVEL READ COMMITTED">>, []),
    pg_cached(Conn, <<"aiv_lock_id">>, <<"SELECT pg_catalog.pg_advisory_xact_lock(1095325201, pg_catalog.hashtext($1))">>,
             [<<Namespace/binary, " ", Id/binary>>]),
    pg_cached(Conn, <<"aiv_lock_key">>, <<"SELECT pg_catalog.pg_advisory_xact_lock(1095325202, pg_catalog.hashtext($1))">>,
             [<<Namespace/binary, " ", Key/binary>>]),
    case pg_load(Conn, <<"aiv_by_id">>, <<
        "SELECT request_id, entity_key, revision, frame, checksum FROM public.aiv_ledger_v1 "
        "WHERE namespace=$1 AND request_id=$2"
    >>, [Namespace, Id]) of
        none -> none;
        #{<<"id">> := Id} = Command -> Command
    end.

pg_row(Conn, Namespace, Key) ->
    case pg_load(Conn, <<"aiv_by_key">>, <<
        "SELECT request_id, entity_key, revision, frame, checksum FROM public.aiv_ledger_v1 "
        "WHERE namespace=$1 AND entity_key=$2 ORDER BY revision DESC LIMIT 1"
    >>, [Namespace, Key]) of
        none -> {0, #{}};
        #{<<"key">> := Key, <<"version">> := V, <<"value">> := Value} -> {V + 1, Value}
    end.

%% The immutable frame is both the accepted value and the source of its
%% receipt. No projection can commit independently of the idempotency key.
pg_load(Conn, Name, Sql, Params) ->
    case pg_cached(Conn, Name, Sql, Params) of
        #{rows := []} -> none;
        #{rows := [[Id, Key, Revision, Bytes, Checksum]]} ->
            Checksum = erlang:crc32(Bytes),
            {write, Command} = parse(Bytes),
            #{<<"id">> := Id, <<"key">> := Key, <<"version">> := V} = Command,
            Revision = V + 1,
            Command
    end.

pg_insert(Conn, Namespace, Command, Bytes) ->
    #{<<"id">> := Id, <<"key">> := Key, <<"version">> := V} = Command,
    pg_query(Conn, <<"SET LOCAL synchronous_commit = on">>, []),
    #{num_rows := 1} = pg_cached(Conn, <<"aiv_insert">>, <<
        "INSERT INTO public.aiv_ledger_v1(namespace, request_id, entity_key, revision, frame, checksum) "
        "VALUES ($1,$2,$3,$4,$5,$6)"
    >>, [Namespace, Id, Key, V + 1, Bytes, erlang:crc32(Bytes)]),
    ok.
