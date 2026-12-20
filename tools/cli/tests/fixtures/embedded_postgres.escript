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
    %% A failed application call must disconnect without committing. A second
    %% write using the same primary key must succeed on a fresh connection.
    try Tx(fun(C) -> Insert(C), throw(cancelled) end) of
        _ -> error(committed)
    catch throw:cancelled -> ok end,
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
