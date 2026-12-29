#!/usr/bin/env escript
%% Every value of a namespace, opened with its keys by the functions of the service itself. The
%% program is one that a test has built with debug_info. A row that does not open ends this.
%% Usage: opened.escript PROGRAM NAMESPACE. Each line is TABLE HEX, one for each text in a row and
%% one for the whole row as PostgreSQL prints it, where bytes are digits.
%% opened.escript PROGRAM NAMESPACE parts: a line for each version, KIND REVISION KEY, and then for
%% each part HOLDER=FIELD,.. with the name of a person, KIND/KEY of a record, or nobody.
%% opened.escript PROGRAM NAMESPACE erase NAME or KIND KEY: the one statement that is the erasure, and
%% nothing of what `aivk people erase --due` does after it.
%% opened.escript PROGRAM NAMESPACE row HEX KIND KEY: what somebody reads in an old row of a person, the
%% name and the reference that stands for them in this record.
-mode(compile).

main([File, Name | What]) ->
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    {_, Beam} = lists:keyfind("aiv_entry.beam", 1, Files),
    {ok, {aiv_entry, [{abstract_code, {raw_abstract_v1, Forms}}]}} = beam_lib:chunks(Beam, [abstract_code]),
    {ok, aiv_entry, Code} = compile:forms(Forms, [binary, export_all]),
    {module, aiv_entry} = code:load_binary(aiv_entry, File, Code),
    Ns = aiv_entry:pg_namespace(Name),
    main(What, Ns, aiv_entry:pg_schema(Ns), aiv_entry:pg_connect("AIV_ADMIN_DATABASE_URL")).

main(["erase" | Whom], Ns, Schema, Pool) ->
    {ok, 1} = aiv_entry:pg_transaction(Pool, fun(Conn) ->
        {_, #{people := Own} = Seal} = aiv_entry:pg_storage(Conn, Ns),
        Index = case [list_to_binary(One) || One <- Whom] of
            [Person] -> aiv_entry:people_index(Seal, Person);
            [Kind, Key] -> aiv_entry:people_stands(Seal, crypto:hash(sha256, aiv_entry:people_name(aiv_entry:kind(Kind), Key)))
        end,
        #{rows := [[Holder, Row]]} = aiv_entry:pg_query(Conn, <<"SELECT holder, sealed FROM ", Schema/binary, ".keys WHERE name=$1">>, [Index]),
        [New, _] = Gone = aiv_entry:people_held(Seal, Holder, aiv_entry:seal_erased(Holder, aiv_entry:seal_kept(Own, Holder, Row), 1, 0)),
        297 = byte_size(New),
        #{num_rows := Done} = aiv_entry:pg_query(Conn, <<"UPDATE ", Schema/binary, ".keys SET sealed=$2, name=$3 WHERE holder=$1">>, [Holder | Gone]),
        Done
    end, [{timeout, infinity}]);
main(["row", Row, Kind, Key], Ns, _, Pool) ->
    {ok, Said} = aiv_entry:pg_transaction(Pool, fun(Conn) ->
        {_, Seal} = aiv_entry:pg_storage(Conn, Ns),
        <<Holder:17/binary, Sealed/binary>> = binary:decode_hex(list_to_binary(Row)),
        #{name := Name} = Who = aiv_entry:people_who(Seal, binary:part(Holder, 1, 16), Sealed),
        [Name, $\s, aiv_entry:people_ref(Seal, Ns, aiv_entry:kind(list_to_binary(Kind)), list_to_binary(Key), Who)]
    end, [{timeout, infinity}]),
    io:put_chars(Said);
main(["parts"], Ns, Schema, Pool) ->
    {ok, Lines} = aiv_entry:pg_transaction(Pool, fun(Conn) ->
        {_, Seal} = aiv_entry:pg_storage(Conn, Ns),
        Rows = fun(Sql) -> #{rows := Found} = aiv_entry:pg_query(Conn, Sql, []), Found end,
        Records = #{crypto:hash(sha256, Whole) => Whole || Row <- Rows(<<"SELECT ", (aiv_entry:people_rows(Schema, <<"records">>, <<"records">>))/binary>>), {Whole, _} <- [aiv_entry:people_line(Seal, Row)]},
        Short = fun(Whole) -> [Tag, Key] = binary:split(Whole, <<0>>), [hd(binary:split(Tag, <<" ">>)), $/, Key] end,
        Names = #{Holder => case {Holder, aiv_entry:seal_says(Keys)} of {_, none} -> <<"erased">>; {<<2, _/binary>>, Own} -> Own; {_, Own} -> Short(map_get(Own, Records)) end
                  || [Holder | _] = Row <- Rows(<<"SELECT ", (aiv_entry:people_rows(Schema, <<"keys">>, <<"keys">>))/binary>>), Keys <- [aiv_entry:people_open(<<"keys">>, Seal, Row)]},
        [begin
            {Parts, About} = aiv_entry:open_head(Seal, 0, [I, K, V, byte_size(Frame), Frame]),
            #{<<"kind">> := Tag, <<"key">> := Key} = json:decode(About),
            [hd(binary:split(Tag, <<" ">>)), $\s, integer_to_binary(V), $\s, Key,
             [[$\s, case Holders of [] -> <<"nobody">>; [Holder] -> map_get(Holder, Names) end, $=, lists:join($,, Fields)] || {Holders, Fields, _} <- Parts], $\n]
        end || [I, K, V, Frame] <- Rows(<<"SELECT request_id, entity_key, revision, frame FROM ", Schema/binary, ".ledger ORDER BY revision, entity_key">>)]
    end, [{timeout, infinity}]),
    io:put_chars(lists:sort([iolist_to_binary(Line) || Line <- Lines]));
main([], Ns, Schema, Pool) ->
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
            ++ [{<<"ledger">>, [element(2, aiv_entry:pg_auth_frame(aiv_entry:people_frames(aiv_entry:people_asks(Conn), Schema, Seal, [Row]), Row))
                               || Row <- Rows(<<"request_id, entity_key, revision, frame">>, <<"ledger">>)]},
                {<<"activations">>, [zlib:unzip(aiv_entry:activation_text(Seal, Row)) || Row <- Rows(<<"epoch, timestamptz_send(at), sealed">>, <<"activations">>)]},
                {<<"sessions">>, [case aiv_entry:session_unseal(Seal, Id, Own) of <<Digest/binary>> -> Digest end || [Id, Own] <- Rows(<<"id, sealed">>, <<"sessions">>)]}]
    end, [{timeout, infinity}]),
    [io:put_chars([Table, " ", binary:encode_hex(Text, lowercase), "\n"]) || {Table, Found} <- All, Text <- texts(Found)].

texts(Text) when is_binary(Text) -> [Text];
texts(List) when is_list(List) -> lists:append([texts(One) || One <- List]);
texts(Tuple) when is_tuple(Tuple) -> texts(tuple_to_list(Tuple));
texts(_) -> [].
