#!/usr/bin/env escript
-mode(compile).
-include_lib("public_key/include/public_key.hrl").
-define(AIV_BUILTIN_PG,true).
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
    Pool = pg_driver(Options),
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
    try Tx(fun(C) -> pg_query(C, <<"SELECT $1::int8">>, [1 bsl 63]) end) of
        _ -> error(truncated)
    catch error:aiv_pg_query_failed -> ok end.
