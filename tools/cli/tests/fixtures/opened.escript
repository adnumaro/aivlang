#!/usr/bin/env escript
%% Every value of a namespace, opened with its keys by the functions of the service itself. The
%% program is one that a test has built with debug_info. A row that does not open ends this.
%% Usage: opened.escript PROGRAM NAMESPACE. Each line is TABLE HEX, one for each text in a row and
%% one for the whole row as PostgreSQL prints it, where bytes are digits.
-mode(compile).

main([File, Name]) ->
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    {_, Beam} = lists:keyfind("aiv_entry.beam", 1, Files),
    {ok, {aiv_entry, [{abstract_code, {raw_abstract_v1, Forms}}]}} = beam_lib:chunks(Beam, [abstract_code]),
    {ok, aiv_entry, Code} = compile:forms(Forms, [binary, export_all]),
    {module, aiv_entry} = code:load_binary(aiv_entry, File, Code),
    Ns = aiv_entry:pg_namespace(Name),
    Schema = aiv_entry:pg_schema(Ns),
    Pool = aiv_entry:pg_connect("AIV_ADMIN_DATABASE_URL"),
    {ok, All} = aiv_entry:pg_transaction(Pool, fun(Conn) ->
        aiv_entry:pg_snapshot(Conn, Schema),
        {_, Seal} = aiv_entry:pg_storage(Conn, Ns),
        Rows = fun(What, Table) ->
            #{rows := Found} = aiv_entry:pg_query(Conn, <<"SELECT ", What/binary, " FROM ", Schema/binary, ".", Table/binary, " AS t">>, []),
            Found
        end,
        Opened = fun(Table) ->
            #{rows := Found} = aiv_entry:pg_query(Conn, <<"SELECT ", (aiv_entry:people_rows(Schema, Table, Table))/binary>>, []),
            [case aiv_entry:people_open(Table, Seal, Row) of invalid -> error({closed, Table}); Open -> Open end || Row <- Found]
        end,
        Sealed = [<<"kinds">>, <<"records">>, <<"keys">>, <<"tokens">>, <<"grants">>, <<"grant_history">>],
        [{Table, Opened(Table)} || Table <- Sealed]
            ++ [{Table, Rows(<<"t::text">>, Table)} || Table <- [<<"contract">>, <<"people">>, <<"ledger">>, <<"sessions">>, <<"activations">> | Sealed]]
            ++ [{<<"ledger">>, [element(2, aiv_entry:pg_auth_frame(Seal, Row)) || Row <- Rows(<<"request_id, entity_key, revision, frame">>, <<"ledger">>)]},
                {<<"activations">>, [zlib:unzip(aiv_entry:activation_text(Seal, Row)) || Row <- Rows(<<"epoch, timestamptz_send(at), sealed">>, <<"activations">>)]},
                {<<"sessions">>, [case aiv_entry:session_unseal(Seal, Id, Own) of <<Digest/binary>> -> Digest end || [Id, Own] <- Rows(<<"id, sealed">>, <<"sessions">>)]}]
    end, [{timeout, infinity}]),
    [io:put_chars([Table, " ", binary:encode_hex(Text, lowercase), "\n"]) || {Table, Found} <- All, Text <- texts(Found)].

texts(Text) when is_binary(Text) -> [Text];
texts(List) when is_list(List) -> lists:append([texts(One) || One <- List]);
texts(Tuple) when is_tuple(Tuple) -> texts(tuple_to_list(Tuple));
texts(_) -> [].
