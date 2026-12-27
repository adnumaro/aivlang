#!/usr/bin/env escript
-mode(compile).
-include_lib("public_key/include/public_key.hrl").
%% HOST

main([Phase]) ->
    ok = logger:set_primary_config(level, none),
    try run(Phase)
    catch _:_:Stack ->
        %% Report test locations only. A failed match may contain credentials.
        io:format("~p~n", [[{F,proplists:get_value(line,L)} || {_,F,_,L} <- Stack]]),
        halt(1)
    end.

run("plain") ->
    Options = pg_options("DATABASE"),
    check(Options, false, 1),
    one_wait(Options),
    prepared(Options),
    refuse([{password,<<"incorrect">>} | Options], aiv_pg_unavailable),
    refuse([{password,<<"é"/utf8>>} | Options], aiv_pg_password_encoding),
    refuse([{username,<<"a",0,"b">>} | Options], aiv_pg_unavailable),
    %% Generate a localhost identity entirely within this disposable test.
    SAN = #'Extension'{extnID = ?'id-ce-subjectAltName', critical = false,
                       extnValue = [{dNSName, "localhost"}]},
    KeyOptions = [{key,{rsa,2048,65537}}, {digest,sha256}],
    [{cert,Cert},{key,{Type,Key}},{cacerts,[CA|_]}] =
        public_key:pkix_test_data(#{root => KeyOptions,
            peer => [{extensions,[SAN]}|KeyOptions]}),
    ok = pem("ca.pem", 'Certificate', CA),
    ok = pem("server.pem", 'Certificate', Cert),
    ok = pem("server.key", Type, Key),
    %% This server still offers plaintext only. TLS must never fall back.
    refuse(tls_options(), aiv_pg_unavailable);
run("tls") ->
    Options = tls_options(),
    TLS = proplists:get_value(ssl, Options),
    Wrong = lists:keystore(server_name_indication, 1, TLS,
                           {server_name_indication, "other.invalid"}),
    refuse([{ssl,Wrong} | Options], aiv_pg_unavailable),
    check(Options, true, 2).

pem(File, Type, Bytes) ->
    file:write_file(File, public_key:pem_encode([{Type,Bytes,not_encrypted}])).

tls_options() ->
    true = os:putenv("AIV_PG_CA_FILE", filename:absname("ca.pem")),
    pg_options("DATABASE").

refuse(Options, Expected) ->
    try aiv_pg_open(Options, infinity) of
        Conn -> aiv_pg_close(Conn), error(unexpected_connection)
    catch error:Expected -> ok end.

check(Options, Secure, Id) ->
    ddl(pg_options("DDL_DATABASE"), Id),
    %% One slot forces the next checkout to reuse or replace the same worker.
    Pool = pg_driver([{pool_size,1}|Options]),
    Tx = fun(F) -> pg_transaction(Pool, F, [{timeout,5000}]) end,
    Insert = fun(C) ->
        #{num_rows := 1} = pg_query(C, <<"INSERT INTO public.receipts VALUES ($1)">>, [Id])
    end,
    %% A refusal commits nothing. A second write using the same primary key must succeed, and
    %% on the same connection, because a new one costs a login for each refusal.
    Own = fun() -> #{rows := [[Now]]} = pg_query(Pool, <<"SELECT pg_backend_pid()">>, []), Now end,
    Cancel = fun(Work) ->
        try Tx(fun(C) -> Work(C), throw(cancelled) end) of
            _ -> error(committed)
        catch throw:cancelled -> ok end
    end,
    Same = Own(),
    [begin Cancel(Insert), Same = Own() end || _ <- [1,2,3]],
    %% After a statement that failed, or on a connection that is gone, the refusal is the same
    %% and the connection is not.
    lists:foldl(fun(Sql, Last) ->
        Cancel(fun(C) -> Insert(C), failed = try pg_query(C, Sql, []) catch error:_ -> failed end end),
        Fresh = Own(),
        true = Fresh =/= Last,
        Fresh
    end, Same, [<<"SELECT 1 / 0">>, <<"SELECT pg_terminate_backend(pg_backend_pid())">>]),
    %% Kill only this disposable writer's own session with a pending write.
    %% A lost connection must not produce a successful commit receipt.
    try Tx(fun(C) ->
            Insert(C),
            pg_query(C, <<"SELECT pg_catalog.pg_terminate_backend(pg_catalog.pg_backend_pid())">>, [])
        end) of
        _ -> error(disconnected_commit)
    catch error:aiv_pg_query_failed -> ok end,
    {ok,ok} = Tx(fun(C) ->
        Insert(C),
        #{rows := [[Secure,<<"pg_catalog,pg_temp">>,<<"read committed">>,<<"on">>]]} =
            pg_query(C, <<"SELECT ssl, current_setting('search_path'), "
                          "current_setting('default_transaction_isolation'), "
                          "current_setting('synchronous_commit') FROM pg_catalog.pg_stat_ssl "
                          "WHERE pid = pg_catalog.pg_backend_pid()">>, []),
        Text = <<"Café ' \" ; $1 \\ <tag> &"/utf8>>,
        Bytes = <<0,255,1,16>>,
        Row = [Text,Bytes,-32768,2147483647,-9223372036854775808,9223372036854775807],
        #{rows := [Row]} = pg_cached(C, <<"values">>,
            <<"SELECT $1::text,$2::bytea,$3::int2,$4::int4,$5::int8,$6::int8">>, Row),
        ok
    end),
    {ok,#{rows := [[Id]]}} = Tx(fun(C) ->
        pg_query(C, <<"SELECT id FROM public.receipts WHERE id = $1">>, [Id])
    end),
    {ok,ok} = Tx(fun vectors/1),
    Backend = <<"SELECT pg_backend_pid()">>,
    #{rows := [[Pid]]} = pg_query(Pool,Backend,[]),
    {ok,#{rows := [[Pid]]}} = Tx(fun(C) -> pg_query(C,Backend,[]) end),
    lists:foreach(fun({Sql, Args}) ->
        try Tx(fun(C) -> pg_query(C, Sql, Args) end) of
            _ -> error(unexpected_query_success)
        catch error:aiv_pg_query_failed -> ok end
    end, [
        {<<"SELECT $1::int8">>, [1 bsl 63]},
        {<<"SELECT $1::integer[]">>, [[1,1 bsl 31]]},
        {<<"SELECT $1::bytea[]">>, [[<<>>, [1,2]]]},
        {<<"SELECT $1::bytea[]">>, [[binary:copy(<<0>>,1048605)]]},
        {<<"SELECT $1::text[]">>, [[<<"a",0,"b">>]]},
        {<<"SELECT $1::int4[]">>, [lists:duplicate(65537,0)]},
        {<<"SELECT $1::oid">>, [1 bsl 32]},
        {<<"SELECT $1::name">>, [binary:copy(<<"a">>,64)]},
        {<<"SELECT $1::bytea[]">>, [lists:duplicate(17,binary:copy(<<1>>,1048604))]},
        {<<"SELECT ARRAY[[1,2],[3,4]]">>, []},
        {<<"SELECT array_fill(1,ARRAY[2],ARRAY[0])">>, []},
        {<<"SELECT array_fill(NULL::int,ARRAY[65536]) FROM generate_series(1,13)">>, []},
        {<<"SELECT 1; SELECT 2">>, []},
        {<<"SELECT 1 / $1::integer">>, [0]}
    ]),
    %% A failed statement must never poison the next transaction.
    #{rows := [[Replacement]]} = pg_query(Pool,Backend,[]),
    true = Replacement =/= Pid,
    {ok,#{rows := [[Id]]}} = Tx(fun(C) ->
        pg_query(C, <<"SELECT id FROM public.receipts WHERE id=$1">>, [Id])
    end).

%% Count the writes on the socket. Each one is followed by one wait.
one_wait(Options) ->
    {gen_tcp,Socket,_} = Conn = aiv_pg_open(Options, infinity),
    Sent = fun() -> {ok,[{send_cnt,N}]} = inet:getstat(Socket,[send_cnt]), N end,
    Run = fun({Label,Sql,Params,Writes}, Known) ->
        Before = Sent(),
        {_, Next} = aiv_pg_query(Conn, Known, Label, Sql, Params),
        Writes = Sent() - Before,
        Next
    end,
    Select = <<"SELECT id FROM public.receipts WHERE id=$1">>,
    Request = fun(Writes) -> [{<<"begin">>,<<"BEGIN">>,[],Writes},
        {<<"limit">>,<<"SET LOCAL statement_timeout = '1500ms'">>,[],Writes},
        {<<"read">>,Select,[1],Writes}, {<<"commit">>,<<"COMMIT">>,[],Writes}] end,
    Known = lists:foldl(Run, #{}, Request(2)),
    Known = lists:foldl(Run, Known, Request(1) ++ Request(1)),
    %% A text without a label is parsed on every use and not remembered.
    #{} = Empty = lists:foldl(Run, #{}, [{none,Select,[1],2},{none,Select,[1],2}]),
    0 = map_size(Empty),
    aiv_pg_close(Conn).

prepared(Options) ->
    Pool = pg_driver([{pool_size,1}|Options]),
    Admin = pg_driver([{pool_size,1}|pg_options("DDL_DATABASE")]),
    Redeploy = fun(Change) ->
        #{num_rows := 1} = pg_query(Admin, <<"SELECT public.redeploy($1)">>, [Change])
    end,
    Backend = fun() ->
        #{rows := [[Pid]]} = pg_query(Pool, <<"SELECT pg_backend_pid()">>, []), Pid
    end,
    Get = fun(Sql, Params) -> maps:get(rows, pg_cached(Pool, <<"probe">>, Sql, Params)) end,
    Refused = fun(Sql, Params) ->
        try Get(Sql, Params) of _ -> error(stale_statement_accepted)
        catch error:aiv_pg_query_failed -> ok end
    end,
    %% One label can carry several texts. Each has a statement of its own.
    First = Backend(),
    [[[7]],[[7]],[[7]]] = [Get(<<"SELECT $1::int4">>, [7]) || _ <- [1,2,3]],
    [[8]] = Get(<<"SELECT $1::int4 + 1">>, [7]),
    [[7]] = Get(<<"SELECT $1::int4">>, [7]),
    #{rows := [[<<"SELECT $1::int4">>,4],[<<"SELECT $1::int4 + 1">>,1]]} = pg_query(Pool, <<
        "SELECT statement, generic_plans + custom_plans FROM pg_catalog.pg_prepared_statements "
        "WHERE name LIKE 'probe%' ORDER BY statement">>, []),
    %% A prepared FETCH serves another cursor with other columns.
    Page = fun(Select) ->
        {ok,Rows} = pg_transaction(Pool, fun(C) ->
            pg_cached(C, <<"page">>, <<"DECLARE probe CURSOR FOR ",Select/binary>>, []),
            #{rows := Rows} = pg_cached(C, <<"rows">>, <<"FETCH FORWARD 8 FROM probe">>, []),
            Rows
        end, [{timeout,5000}]),
        Rows
    end,
    [[1]] = Page(<<"SELECT 1::int4">>),
    [[<<"a">>,true]] = Page(<<"SELECT 'a'::text, true">>),
    [[1]] = Page(<<"SELECT 1::int4">>),
    %% A deployment replaces a table and a function below live statements.
    Table = fun(Type, Value) -> Redeploy(<<
        "DROP TABLE IF EXISTS public.changing; CREATE TABLE public.changing(v ",Type/binary,"); "
        "INSERT INTO public.changing VALUES (",Value/binary,"); "
        "GRANT SELECT ON public.changing TO writer">>) end,
    Function = fun(Type, Value) -> Redeploy(<<
        "DROP FUNCTION IF EXISTS public.changing_value(); CREATE FUNCTION public.changing_value() "
        "RETURNS ",Type/binary," LANGUAGE sql STABLE AS 'SELECT ",Value/binary,"'">>) end,
    lists:foreach(fun({Replace, Read}) ->
        Replace(<<"int4">>, <<"5">>),
        %% Enough uses for PostgreSQL to keep one generic plan.
        [[[5]] = Get(Read, []) || _ <- lists:seq(1,8)],
        Pid = Backend(),
        Replace(<<"int4">>, <<"6">>),
        [[6]] = Get(Read, []),
        Pid = Backend(),
        Replace(<<"text">>, <<"7::text">>),
        Refused(Read, []),
        [[<<"7">>]] = Get(Read, []),
        true = Backend() =/= Pid
    end, [{Table, <<"SELECT v FROM public.changing">>},
          {Function, <<"SELECT public.changing_value()">>}]),
    %% The type of a parameter no longer fits the column that it is compared with.
    Table(<<"int4">>, <<"5">>),
    Match = <<"SELECT true FROM public.changing WHERE v = $1">>,
    [[true]] = Get(Match, [5]),
    Table(<<"text">>, <<"7::text">>),
    Refused(Match, [5]),
    [[true]] = Get(Match, [<<"7">>]),
    %% A statement that fails while running leaves with its connection.
    Divide = <<"SELECT 10 / $1::int4">>,
    [[5]] = Get(Divide, [2]),
    Refused(Divide, [0]),
    [[2]] = Get(Divide, [5]),
    %% Above the bound a statement still works, and nothing more is kept.
    Last = Backend(),
    true = Last =/= First,
    Many = [{<<"SELECT $1::int4 + ",(integer_to_binary(N))/binary>>, N} || N <- lists:seq(1,100)],
    Each = fun() -> [[[M]] = Get(Sql, [0]) || {Sql,M} <- Many] end,
    Each(), Each(),
    Long = <<"SELECT 1 /*",(binary:copy(<<"x">>,16384))/binary,"*/">>,
    [[1]] = Get(Long, []),
    #{rows := [[64]]} = pg_query(Pool,
        <<"SELECT count(*) FROM pg_catalog.pg_prepared_statements WHERE name <> ''">>, []),
    Last = Backend().

%% The importer and followers installer issue each DDL command separately.
%% Exercise the real completion tags under a distinct, non-superuser login.
ddl(Options, Id) ->
    Schema = case Id of 1 -> <<"probe_plain">>; 2 -> <<"probe_tls">> end,
    {ok,ok} = pg_transaction(pg_driver(Options), fun(C) ->
        lists:foreach(fun(Sql) ->
            #{num_rows := 0, rows := []} = pg_query(C,Sql,[])
        end, [
            <<"CREATE SCHEMA ",Schema/binary>>,
            <<"REVOKE ALL ON SCHEMA ",Schema/binary," FROM PUBLIC">>,
            <<"GRANT USAGE ON SCHEMA ",Schema/binary," TO writer">>,
            <<"CREATE TABLE ",Schema/binary,".jobs(ticket bytea PRIMARY KEY, actor name)">>,
            <<"CREATE UNIQUE INDEX ON ",Schema/binary,".jobs(actor)">>,
            <<"ALTER TABLE ",Schema/binary,".jobs ENABLE ROW LEVEL SECURITY">>,
            <<"CREATE POLICY service_read ON ",Schema/binary,".jobs FOR SELECT TO writer USING (true)">>,
            <<"GRANT SELECT ON ALL TABLES IN SCHEMA ",Schema/binary," TO writer">>
        ]),
        #{num_rows := 1, rows := [[<<"writer">>]]} = pg_query(C,
            <<"INSERT INTO ",Schema/binary,".jobs VALUES ($1,$2) RETURNING actor">>,
            [<<0,255>>,<<"writer">>]),
        ok
    end, [{timeout,5000}]).

vectors(C) ->
    Catalog = [[0,4294967295],[<<"reader">>,nil],[-32768,32767],<<"item">>,<<"x ">>],
    #{rows := [Catalog]} = pg_query(C, <<
        "SELECT $1::oid[],$2::name[],$3::smallint[],$4::varchar,$5::char(2)">>, Catalog),
    Rows = [[<<0,255>>,nil,<<>>],[-2147483648,0,2147483647],
            [-(1 bsl 63),nil,(1 bsl 63)-1],[<<"x,y">>,<<"Café"/utf8>>,<<>>],
            [true,false,nil],[],nil],
    #{rows := [Rows]} = pg_query(C, <<
        "SELECT $1::bytea[],$2::integer[],$3::bigint[],$4::text[],"
        "$5::boolean[],$6::bytea[],$7::integer[]">>, Rows),
    Keys = [<<K:32>> || K <- lists:seq(1,129)],
    #{num_rows := 129, rows := Values} = pg_query(C, <<
        "SELECT ord,k FROM unnest($1::bytea[]) WITH ORDINALITY AS g(k,ord) ORDER BY ord"
    >>, [Keys]),
    Values = [[I,K] || {I,K} <- lists:enumerate(Keys)],
    #{num_rows := 64, rows := Locks} = pg_query(C, <<
        "SELECT pg_advisory_xact_lock(1095325203,k) FROM unnest($1::integer[]) AS t(k) ORDER BY k"
    >>, [lists:seq(1,64)]),
    Locks = lists:duplicate(64,[nil]),
    %% Transfer sends an entire sixteen-frame batch in one binary Bind.
    Block = binary:copy(<<0,255,1,2>>,262151),
    Indexes = lists:sublist(Keys,16),
    #{num_rows := 16, rows := Batch} = pg_query(C, <<
        "SELECT a,b,v,octet_length(f) FROM ROWS FROM (unnest($1::bytea[]),"
        "unnest($2::bytea[]),unnest($3::bigint[]),unnest($4::bytea[])) AS t(a,b,v,f) ORDER BY v"
    >>,[Indexes,Indexes,lists:seq(1,16),lists:duplicate(16,Block)]),
    Batch = [[K,K,I,1048604] || {I,K} <- lists:enumerate(Indexes)],
    pg_query(C, <<"CREATE TEMP TABLE aiv_selection(ticket bytea PRIMARY KEY) ON COMMIT DROP">>, []),
    #{num_rows := 129} = pg_query(C, <<
        "INSERT INTO pg_temp.aiv_selection SELECT unnest($1::bytea[])">>, [Keys]),
    pg_query(C, <<"DECLARE aiv_web_page NO SCROLL CURSOR FOR "
                  "SELECT ticket FROM pg_temp.aiv_selection WHERE ticket=ANY($1::bytea[]) "
                  "ORDER BY ticket LIMIT $2">>, [Keys,32]),
    #{num_rows := 32} = pg_query(C, <<"FETCH FORWARD 32 FROM aiv_web_page">>, []),
    #{num_rows := 0, rows := []} = pg_query(C, <<"FETCH FORWARD 32 FROM aiv_web_page">>, []),
    pg_query(C, <<"CLOSE aiv_web_page">>, []),
    #{num_rows := 0, rows := []} = pg_query(C, <<
        "INSERT INTO pg_temp.aiv_selection VALUES ($1) ON CONFLICT DO NOTHING RETURNING ticket"
    >>, [hd(Keys)]),
    #{num_rows := 129, rows := Values} = pg_query(C, <<
        "SELECT g.ord,g.k FROM unnest($1::bytea[]) WITH ORDINALITY AS g(k,ord) "
        "JOIN pg_temp.aiv_selection a ON a.ticket=g.k ORDER BY g.ord"
    >>, [Keys]),
    #{num_rows := 129} = pg_query(C, <<"DELETE FROM pg_temp.aiv_selection">>, []),
    ok.
