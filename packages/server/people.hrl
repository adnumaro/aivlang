%% A namespace can keep its people and their grants as rows instead of the file
%% of the operator. The column `people` of the contract says so. Each request
%% then authorizes itself in the statement that reads or writes the record.
-ifdef(AIV_PEOPLE).
pg_storage(Conn, Ns) ->
    #{rows := [[Rows]]} = pg_query(Conn, <<
        "SELECT EXISTS (SELECT FROM pg_catalog.pg_attribute a "
        "JOIN pg_catalog.pg_class c ON c.oid=a.attrelid "
        "JOIN pg_catalog.pg_namespace n ON n.oid=c.relnamespace "
        "WHERE n.nspname=$1 AND c.relname='contract' AND a.attname='people' AND NOT a.attisdropped)"
    >>, [pg_schema(Ns)]),
    Seal = case Rows of
        true -> people_keys(Ns);
        false -> pg_keys(Ns, aiv_storage())
    end,
    {pg_schema(Ns), Seal}.

%% The start needs the time of a whole audit. The requests get connections on which
%% PostgreSQL ends each statement.
-define(PEOPLE_LIMIT, 1500).
-define(PEOPLE_REQUEST, 5000).
pg_requests({aiv_pg, First, _}, {_, #{people := true}}) ->
    true = unlink(First),
    true = exit(First, kill),
    pg_driver([{statement_limit, ?PEOPLE_LIMIT} | pg_options("AIV_DATABASE_URL")]);
pg_requests(Pool, _) -> Pool.

%% All statements of a request share its time, with the wait for a connection.
people_timed({postgres, Pool, Storage}) ->
    {postgres, {Pool, erlang:monotonic_time(millisecond) + ?PEOPLE_REQUEST}, Storage}.

people_query({{aiv_pg, Pool, _}, Deadline}, Name, Sql, Params) ->
    Left = Deadline - erlang:monotonic_time(millisecond),
    true = Left > ?PEOPLE_LIMIT,
    pg_cached({aiv_pg, Pool, Left}, Name, Sql, Params).

pg_policy(Ns, #{people := true}) -> pg_people_query(Ns);
pg_policy(Ns, _) -> pg_policy_query(Ns).

%% The limit of records is no part of this shape, so an operator can change it.
people_keys(Ns) -> people_keys(Ns, aiv_storage()).

people_keys(Ns, Policy) ->
    Shape = aiv_people_shape(),
    Seal = seal_keys(<<"postgres", Ns/binary>>, Policy, Shape),
    Seal#{people => true, contract_shape => Shape}.

people_check(Name) ->
    seal_admin(fun() ->
        #{proof := Proof} = people_keys(pg_namespace(Name)),
        Proof
    end).

%% The operator writes this row with the deployment login. The fingerprint of
%% the token arrives in the input, never as an argument.
people_row(Name, Person) ->
    seal_admin(fun() ->
        Seal = people_keys(pg_namespace(Name)),
        Subject = list_to_binary(Person),
        match = identifier(Subject),
        {ok, Line} = file:read_line(standard_io),
        Digest = string:trim(Line),
        match = hex(Digest),
        Token = crypto:hash(sha256, people_token(Seal, Digest)),
        Index = people_index(Seal, Subject),
        Sealed = people_seal(Seal, <<"token">>, [Token, Index], Digest, Subject),
        json:encode(#{token => binary:encode_hex(Token), person => binary:encode_hex(Index),
                      sealed => binary:encode_hex(Sealed)})
    end).

people_index(Seal, Person) -> seal_index(Seal, <<"person">>, Person).
people_token(Seal, Digest) -> seal_index(Seal, <<"token">>, Digest).

%% A seal covers the kind of the row, its indexes and its role. A copy in another
%% row does not open. The names inside are for the service only.
people_aad(#{context := Context}, Kind, Bound) ->
    iolist_to_binary([<<"aiv/people/1">>, 0, Kind, 0, Context, 0, Bound]).

people_seal(Seal, Kind, Bound, First, Second) ->
    seal_original(Seal, people_aad(Seal, Kind, Bound),
                  <<(byte_size(First)):16, First/binary, Second/binary>>).

people_unseal(Seal, Kind, Bound, Sealed) ->
    case people_decrypt(Seal, Kind, Bound, Sealed) of
        <<Size:16, First:Size/binary, Second/binary>> -> {First, Second};
        _ -> invalid
    end.

people_decrypt(#{algorithm := Cipher, data := Key} = Seal, Kind, Bound,
               <<Nonce:12/binary, Tag:16/binary, Body/binary>>) ->
    crypto:crypto_one_time_aead(Cipher, Key, Nonce, Body, people_aad(Seal, Kind, Bound), Tag, false);
people_decrypt(_, _, _, _) -> error.

%% Where a page ends, in a form that tells nothing about the other rows.
people_position(Seal, Bound, Bytes) ->
    binary:encode_hex(seal_original(Seal, people_aad(Seal, <<"position">>, Bound), Bytes), lowercase).

%% The same for a link in a page. The same place has the same link, or a page with one would
%% differ each time and a browser would never hear that it has the page already. The nonce is a
%% keyed digest of the place: two places share one as seldom as two random ones do. It tells
%% whether two pages end with the same row, which both of them show.
people_place(#{algorithm := Cipher, data := Key} = Seal, Bound, Bytes) ->
    AAD = people_aad(Seal, <<"position">>, Bound),
    <<Nonce:12/binary, _/binary>> = seal_index(Seal, <<"position">>, [AAD, 0, Bytes]),
    {Body, Tag} = crypto:crypto_one_time_aead(Cipher, Key, Nonce, Bytes, AAD, 16, true),
    binary:encode_hex(<<Nonce/binary, Tag/binary, Body/binary>>, lowercase).

%% A position of another key opens nothing. Ask for the first page anyway, and say
%% so only to somebody who may see that page.
people_after(_, _, <<>>, First) -> {known, First};
people_after(Seal, Bound, Position, First) ->
    Size = byte_size(First),
    try people_decrypt(Seal, <<"position">>, Bound, binary:decode_hex(Position)) of
        <<Bytes:Size/binary>> -> {known, Bytes};
        _ -> {unknown, First}
    catch error:badarg -> {unknown, First} end.

people_position_known(known) -> ok;
people_position_known(unknown) -> throw(aiv_position).

%% Step along the index, one row at a time from the position. PostgreSQL expects few
%% grants when most records or people have few. It could then read and sort all of
%% them, also where there are many. For a single next row the index always wins.
people_walk_sql(Schema, First, Next, By, From, Limit) ->
    Row = <<"SELECT g.entity_key, g.person, g.role, g.seq, g.sealed FROM ",
            Schema/binary, ".grants AS g WHERE ">>,
    One = <<" ORDER BY g.", By/binary, " LIMIT 1">>,
    <<"WITH RECURSIVE w AS ((", Row/binary, First/binary, " AND g.", By/binary, ">", From/binary, One/binary,
      ") UNION ALL SELECT n.* FROM w CROSS JOIN LATERAL (", Row/binary, Next/binary,
      " AND g.", By/binary, ">w.", By/binary, One/binary, ") AS n) SELECT * FROM w LIMIT ", Limit/binary>>.

people_role(1) -> member;
people_role(2) -> editor;
people_role(3) -> owner.

%% One row even for an unknown token, so that a missing contract is a failure and
%% never looks like an empty answer.
people_from(Schema) ->
    <<" FROM ", Schema/binary, ".contract AS k LEFT JOIN ", Schema/binary,
      ".tokens AS t ON t.token=pg_catalog.sha256($1)">>.

people_grant(Schema) ->
    <<" LEFT JOIN ", Schema/binary, ".grants AS g ON g.entity_key=$2 AND g.person=t.person">>.

people_latest(Schema) -> people_latest(Schema, <<"g.entity_key">>).
people_latest(Schema, Entity) ->
    <<" LEFT JOIN LATERAL (SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
      ".ledger WHERE entity_key=", Entity/binary, " ORDER BY revision DESC LIMIT 1) AS latest ON true">>.

people_select({postgres, _, {_, Seal}} = Live, Digest, Name, Fields, Joins, Params) ->
    Token = people_token(Seal, Digest),
    {Person, Sealed, Rows} = people_ask(Live, Token, Name, Fields, Joins, Params),
    gate_require(Person =/= nil),
    Stored = crypto:hash(sha256, Token),
    case people_unseal(Seal, <<"token">>, [Stored, Person], Sealed) of
        {Digest, Subject} -> {#{name => Subject, person => Person, sealed => Sealed, token => Token}, Rows};
        _ -> throw(aiv_denied)
    end.

people_ask({postgres, Pool, {Schema, Seal}}, Token, Name, Fields, Joins, Params) ->
    #{rows := [First | _] = Rows} = people_query(Pool, Name, <<
        "SELECT ", (pg_contract_fields())/binary,
        ", pg_catalog.current_setting('statement_timeout'), share, k.owned"
        ", grant_epoch, grant_digest, people, t.person, t.sealed", Fields/binary,
        (people_from(Schema))/binary, Joins/binary
    >>, [Token | Params]),
    {_, _, _, Role} = aiv_storage(),
    {Role, [Timeout, Share, Most, Epoch, Active, <<"rows">>, Person, Sealed | _]} =
        pg_check_binding(Seal, <<"read committed">>, First),
    Timeout = <<(integer_to_binary(?PEOPLE_LIMIT))/binary, "ms">>,
    {Policy, _, _, _} = gate_policy(),
    case Active of
        <<>> -> throw(aiv_denied);
        %% The forms of this program say both rules. Another row is no authority.
        Policy when Epoch > 0 -> {Share, Most} = {atom_to_binary(web_share()), web_owned()};
        _ -> throw(aiv_stale_directory)
    end,
    {Person, Sealed, [lists:nthtail(16, Row) || Row <- Rows]}.

%% The own grant. A row whose seal does not open is no grant.
people_mine(Seal, Key, #{person := Person} = Self, Number, Sealed) ->
    gate_require(Number =/= nil),
    {Subject, Role} = people_named(Seal, Key, Person, Number, Sealed),
    #{name := Subject} = Self,
    Self#{role => Role, grant => Sealed}.

people_named(Seal, Key, Person, Number, Sealed) ->
    Bound = [seal_index(Seal, <<"entity">>, Key), Person, Number],
    case people_unseal(Seal, <<"grant">>, Bound, Sealed) of
        {Key, Subject} -> {Subject, people_role(Number)};
        _ -> throw(aiv_denied)
    end.

people_apply({read, Key}, _, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    Entity = seal_index(Seal, <<"entity">>, Key),
    {Self, [[Number, Sealed | Frame]]} = people_select(Live, Digest, <<"aiv_people_read">>,
        <<", g.role, g.sealed, " ?AIV_LATEST>>,
        <<(people_grant(Schema))/binary, (people_latest(Schema))/binary>>, [Entity]),
    #{role := Role} = people_mine(Seal, Key, Self, Number, Sealed),
    {Version, Value} = people_value(Seal, Key, Frame),
    {#{<<"key">> => Key, <<"version">> => Version, <<"value">> => gate_read(Role, Value)}, read};
%% For a view. No row of a token has the digest of no bytes, so nobody is there without one.
people_apply({seen, Key}, _, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    Entity = seal_index(Seal, <<"entity">>, Key),
    By = case gate_open() of true -> <<"$2">>; false -> <<"g.entity_key">> end,
    Ask = [<<"aiv_people_seen">>, <<", g.role, g.sealed, " ?AIV_LATEST>>,
           <<(people_grant(Schema))/binary, (people_latest(Schema, By))/binary>>, [Entity]],
    {Self, [[Number, Sealed | Frame]]} = case Digest of
        none -> {_, _, Rows} = apply(fun people_ask/6, [Live, <<>> | Ask]), {none, Rows};
        _ -> apply(fun people_select/6, [Live, Digest | Ask])
    end,
    Role = case Number of nil -> denied; _ -> maps:get(role, people_mine(Seal, Key, Self, Number, Sealed)) end,
    gate_seen(Key, Role, fun() -> people_value(Seal, Key, Frame) end);
people_apply({write, #{<<"key">> := Key, <<"version">> := V, <<"id">> := Id} = Command},
             Ns, Digest, Live) ->
    gate_require(V > 0),
    Request = people_request(Key, Id),
    {Self, Previous, Prior} = people_record(Live, Digest, Key, Request),
    #{name := Subject, role := Role} = Self,
    gate_writer(Role, Command),
    Bound = Command#{<<"id">> := Request, <<"actor">> => gate_ref(Ns, Key, Subject)},
    case {Prior, Previous} of
        {Bound, _} -> {receipt(Command), replay};
        {none, {V, Value}} ->
            ok = gate_vote(Command, Value),
            case people_store(Live, Self, Bound) of
                true -> {receipt(Command), commit};
                false -> people_again(Live, Digest, Command, Bound, aiv_denied)
            end;
        _ -> throw(aiv_denied)
    end;
%% Some fields of a record, for an act of a page. No route in JSON makes this one. The steps
%% are those of gate_change. Between the look and the write somebody else can be faster. Then
%% nothing is stored, and a second look says who it was.
people_apply({change, Key, Id, V, Fields}, Ns, Digest, Live) ->
    Request = people_request(Key, Id),
    {#{name := Subject, role := Role} = Self, {Now, Previous}, Prior} =
        people_record(Live, Digest, Key, Request),
    gate_require(Role =:= owner),
    Command = #{<<"id">> => Id, <<"key">> => Key, <<"version">> => V},
    Same = fun(Saved) -> gate_again(gate_same(Saved, Command, Fields)) end,
    case Prior of
        none ->
            gate_fresh(V =:= Now),
            Next = Command#{<<"value">> => maps:merge(Previous, Fields)},
            gate_writer(Role, Next),
            ok = gate_vote(Next, Previous),
            Bound = Next#{<<"id">> := Request, <<"actor">> => gate_ref(Ns, Key, Subject)},
            case people_store(Live, Self, Bound) of
                true -> {receipt(Command), commit};
                false ->
                    {_, _, Other} = people_record(Live, Digest, Key, Request),
                    gate_fresh(Other =/= none),
                    Same(Other),
                    {receipt(Command), replay}
            end;
        _ ->
            Same(Prior),
            {receipt(Command), replay}
    end;
%% Everybody whom the service knows may create records. How many is no right.
people_apply({may, create}, _, Digest, Live) ->
    _ = people_select(Live, Digest, <<"aiv_people_who">>, <<>>, <<>>, []),
    {#{}, read};
%% The key comes from the person and the request, so that a repetition finds it.
people_apply({create, Id, Value}, Ns, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    {#{name := Subject, person := Person} = Self, _} =
        people_select(Live, Digest, <<"aiv_people_who">>, <<>>, <<>>, []),
    Key = <<(owned_hash(<<"record">>, Ns, Subject, Id))/binary, ".01">>,
    Command = #{<<"key">> => Key, <<"id">> => Id, <<"version">> => 0, <<"value">> => Value},
    Bound = Command#{<<"id">> := people_request(Key, Id), <<"actor">> => gate_ref(Ns, Key, Subject)},
    try gate_vote(Command, #{}) of
        ok ->
            [Index, Entity, 1, Frame] = people_frame(Seal, Bound),
            Done = people_call(Live, Self, <<"aiv_people_create">>,
                <<Schema/binary, ".create_record($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)">>,
                [Entity, Index, Frame,
                 people_seal(Seal, <<"grant">>, [Entity, Person, 3], Key, Subject),
                 people_change(Seal, Key, Entity, Self, Subject, Person, 3), web_owned()]),
            case Done of
                true -> {receipt(Command), commit};
                false -> people_again(Live, Digest, Command, Bound, aiv_denied)
            end
    catch throw:Refusal ->
        %% An accepted request keeps its receipt, also under another rule.
        people_again(Live, Digest, Command, Bound, Refusal)
    end;
people_apply({What, After, Limit}, _, Digest, {postgres, _, {Schema, Seal}} = Live)
        when What =:= collection; What =:= shown ->
    {Name, Columns} = case What of
        collection -> {<<"aiv_people_list">>, <<"revision">>};
        shown -> {<<"aiv_people_shown">>, <<?AIV_COLUMNS>>}
    end,
    {Known, <<From:64>>} = people_after(Seal, <<"list">>, After, <<0:64>>),
    {#{name := Subject, person := Person}, Rows} = people_select(Live, Digest, Name,
        <<", m.entity_key, m.role, m.seq, m.sealed, l.*">>,
        <<" LEFT JOIN LATERAL (", (people_walk_sql(Schema, <<"g.person=t.person">>, <<"g.person=w.person">>,
                                                   <<"seq">>, <<"$2">>, <<"$3">>))/binary,
          ") AS m ON true LEFT JOIN LATERAL (SELECT ", Columns/binary, " FROM ", Schema/binary,
          ".ledger WHERE entity_key=m.entity_key ORDER BY revision DESC LIMIT 1) AS l ON true "
          "ORDER BY m.seq">>,
        [From, Limit + 1]),
    people_position_known(Known),
    {Page, Next} = people_page(Rows, Limit, fun([_, _, Seq | _]) ->
        case What of
            collection -> people_position(Seal, <<"list">>, <<Seq:64>>);
            shown -> people_place(Seal, <<"list">>, <<Seq:64>>)
        end
    end),
    Items = lists:flatmap(fun([Entity, Number, _, Sealed | [First | _] = Latest]) ->
        case people_unseal(Seal, <<"grant">>, [Entity, Person, Number], Sealed) of
            {Key, Subject} when What =:= collection, First =/= nil -> [#{<<"key">> => Key, <<"version">> => First}];
            {Key, Subject} when First =/= nil ->
                {Version, Value} = people_value(Seal, Key, Latest),
                [gate_shown(people_role(Number), #{<<"key">> => Key, <<"version">> => Version, <<"value">> => Value})];
            _ -> []
        end
    end, Page),
    {#{<<"items">> => Items, <<"next">> => Next}, read};
people_apply({people, Key, After, Limit}, _, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    Entity = seal_index(Seal, <<"entity">>, Key),
    {Known, From} = people_after(Seal, Entity, After, <<0:256>>),
    {Self, [[Number, Sealed | _] | _] = Rows} = people_select(Live, Digest, <<"aiv_people_of">>,
        <<", g.role, g.sealed, m.person, m.role, m.sealed">>,
        <<(people_grant(Schema))/binary, " LEFT JOIN LATERAL (",
          (people_walk_sql(Schema, <<"g.entity_key=$2">>, <<"g.entity_key=$2">>,
                           <<"person">>, <<"$3">>, <<"$4">>))/binary,
          ") AS m ON true ORDER BY m.person">>,
        [Entity, From, Limit + 1]),
    #{role := Role} = people_mine(Seal, Key, Self, Number, Sealed),
    gate_require(people_shares(Role)),
    people_position_known(Known),
    {Page, Next} = people_page([Row || [_, _ | Row] <- Rows], Limit, fun([Person | _]) ->
        people_position(Seal, Entity, Person)
    end),
    Items = lists:flatmap(fun([Person, Own, Row]) ->
        case people_unseal(Seal, <<"grant">>, [Entity, Person, Own], Row) of
            {Key, Subject} ->
                [#{<<"person">> => Subject, <<"role">> => atom_to_binary(people_role(Own))}];
            _ -> []
        end
    end, Page),
    {#{<<"items">> => Items, <<"next">> => Next}, read};
people_apply({share, Key, Subject, Given}, _, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    Entity = seal_index(Seal, <<"entity">>, Key),
    {Who, [[Number, Sealed]]} = people_select(Live, Digest, <<"aiv_people_grant">>,
        <<", g.role, g.sealed">>, people_grant(Schema), [Entity]),
    #{grant := Grant} = Self = people_mine(Seal, Key, Who, Number, Sealed),
    Person = people_index(Seal, Subject),
    Role = case Given of
        <<"none">> -> 0;
        <<"member">> -> 1;
        <<"editor">> -> 2;
        _ -> throw(aiv_invalid)
    end,
    %% The function checks the rule. Its refusal tells nothing about the person.
    gate_require(people_call(Live, Self, <<"aiv_people_share">>,
        <<Schema/binary, ".share($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)">>,
        [Entity, Grant, Person, Role,
         people_seal(Seal, <<"grant">>, [Entity, Person, Role], Key, Subject),
         people_change(Seal, Key, Entity, Self, Subject, Person, Role), atom_to_binary(web_share())])),
    {#{<<"key">> => Key, <<"person">> => Subject, <<"role">> => Given}, commit};
people_apply(_, _, _, _) -> throw(aiv_invalid).

%% Whether the token belongs to somebody, after a refusal that does not say it.
people_knows(Digest, Db) ->
    try people_select(people_timed(Db), Digest, <<"aiv_people_who">>, <<>>, <<>>, []) of _ -> true
    catch throw:aiv_denied -> false end.

people_shares(Role) ->
    case web_share() of
        none -> false;
        editor -> Role =:= editor orelse Role =:= owner;
        owner -> Role =:= owner
    end.

%% A request ID belongs to its record. Only an owner writes one.
people_request(Key, Id) ->
    binary:encode_hex(crypto:hash(sha256, [<<"aiv/people/1/request">>, 0, Key, 0, Id]), lowercase).

people_frame(Seal, Bound) ->
    Bytes = iolist_to_binary(json:encode(Bound)),
    true = byte_size(Bytes) =< ?MAX_FRAME,
    seal_frame(Seal, 0, Bound, Bytes).

people_change(Seal, Key, Entity, #{name := Actor, person := Index}, Subject, Person, Role) ->
    people_seal(Seal, <<"history">>, [Entity, Person, Role, Index], Key,
                <<Subject/binary, 0, Actor/binary>>).

people_value(_, _, [nil, nil, nil, nil]) -> {0, #{}};
people_value(Seal, Key, Frame) ->
    {Command, _} = pg_auth_frame(Seal, Frame),
    pg_value(Key, Command).

%% The latest revision and what this request has left before, in one snapshot.
people_record({postgres, _, {Schema, Seal}} = Live, Digest, Key, Request) ->
    Entity = seal_index(Seal, <<"entity">>, Key),
    {Who, [[Number, Sealed, A, B, C, D | Saved]]} = people_select(Live, Digest, <<"aiv_people_prior">>,
        <<", g.role, g.sealed, " ?AIV_LATEST ", q.request_id, q.entity_key, q.revision, q.frame">>,
        <<(people_grant(Schema))/binary, (people_latest(Schema))/binary,
          " LEFT JOIN ", Schema/binary, ".ledger AS q ON q.request_id=$3 AND g.entity_key IS NOT NULL">>,
        [Entity, seal_index(Seal, <<"request">>, Request)]),
    Self = people_mine(Seal, Key, Who, Number, Sealed),
    Prior = case Saved of
        [nil, nil, nil, nil] -> none;
        _ -> {Command, _} = pg_auth_frame(Seal, Saved), Command
    end,
    {Self, people_value(Seal, Key, [A, B, C, D]), Prior}.

%% A function that wrote nothing met another writer or the same request. Look
%% once more, because the same request has a receipt.
people_again(Live, Digest, #{<<"key">> := Key} = Command, #{<<"id">> := Request} = Bound, Refusal) ->
    Prior = try {_, _, Found} = people_record(Live, Digest, Key, Request), Found
            catch throw:_ -> none end,
    case Prior of
        Bound -> {receipt(Command), replay};
        none -> throw(Refusal);
        _ -> throw(aiv_sent)
    end.

%% Whether the next revision of the record is this one now.
people_store({postgres, _, {Schema, Seal}} = Live, #{grant := Grant} = Self, Bound) ->
    [Index, Entity, Revision, Frame] = people_frame(Seal, Bound),
    Done = people_call(Live, Self, <<"aiv_people_write">>,
        <<Schema/binary, ".write($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)">>,
        [Entity, Grant, 3, Index, Revision, Frame]),
    Done =:= Revision.

%% Every function takes what this service was built for and the exact row of the
%% token that it opened. A row that changed since then stops the call.
people_call({postgres, Pool, {_, #{proof := Proof}}}, #{token := Token, sealed := Sealed}, Name, Call, Params) ->
    {Policy, _, _, _} = gate_policy(),
    #{rows := [[Done]]} = people_query(Pool, Name, <<"SELECT ", Call/binary>>,
                                       [Proof, Policy, Token, Sealed | Params]),
    Done.

people_page([[nil | _]], _, _) -> {[], null};
people_page(Rows, Limit, Position) when length(Rows) > Limit ->
    {Page, [_]} = lists:split(Limit, Rows),
    {Page, Position(lists:last(Page))};
people_page(Rows, _, _) -> {Rows, null}.

%% The rows whose seal does not open, each as the condition that finds it. They
%% give no right. The service login cannot read the history of the grants.
-define(PEOPLE_NAMED, 100).
people_verify(Conn, {Schema, #{people := true} = Seal}) ->
    lists:append([people_unread(Conn, Schema, Table, Seal) || Table <- [<<"tokens">>, <<"grants">>]]);
people_verify(_, _) -> [].

people_unread(Conn, Schema, Table, Seal) ->
    people_walk(Conn, 1000, <<(people_columns(Table))/binary, " FROM ", Schema/binary, ".", Table/binary>>,
        fun(Rows, Bad) -> Bad ++ [people_where(Table, Row) || Row <- Rows, people_open(Table, Seal, Row) =:= invalid] end, []).

%% Only a record that does not open stops the walk over the records. Name it then.
people_unread_records(Conn, Schema, [#{people := true} | _] = Seals) ->
    people_walk(Conn, 16, <<?AIV_COLUMNS " FROM ", Schema/binary, ".ledger">>, fun(Rows, Bad) ->
        Bad ++ [people_where(<<"ledger">>, Row) || Row <- Rows, not lists:any(fun(Seal) ->
            try pg_auth_frame(Seal, Row) of _ -> true catch _:_ -> false end
        end, Seals)]
    end, []);
people_unread_records(_, _, _) -> [].

people_records(Conn, Schema, Seals, [], Walk) ->
    try Walk() catch error:Reason:Stack ->
        case people_unread_records(Conn, Schema, Seals) of
            [] -> erlang:raise(error, Reason, Stack);
            Bad -> throw({aiv_unreadable, Bad})
        end
    end;
people_records(Conn, Schema, Seals, Bad, _) ->
    throw({aiv_unreadable, Bad ++ people_unread_records(Conn, Schema, Seals)}).

people_walk(Conn, Size, From, Visit, Acc) ->
    pg_query(Conn, <<"DECLARE aiv_people NO SCROLL CURSOR FOR SELECT ", From/binary>>, []),
    people_fetch(Conn, <<"FETCH FORWARD ", (integer_to_binary(Size))/binary, " FROM aiv_people">>, Visit, Acc).

people_fetch(Conn, Fetch, Visit, Acc) ->
    case pg_cached(Conn, <<"aiv_people">>, Fetch, []) of
        #{rows := Rows} when Rows =:= []; is_list(Acc), length(Acc) >= ?PEOPLE_NAMED ->
            pg_query(Conn, <<"CLOSE aiv_people">>, []),
            Acc;
        #{rows := Rows} -> people_fetch(Conn, Fetch, Visit, Visit(Rows, Acc))
    end.

people_columns(<<"tokens">>) -> <<"token, person, sealed">>;
people_columns(<<"grants">>) -> <<"entity_key, person, role, sealed">>;
people_columns(<<"grant_history">>) -> <<"at::text, entity_key, person, role, actor, sealed">>.

people_open(<<"tokens">>, Seal, [Token, Person, Sealed]) ->
    people_unseal(Seal, <<"token">>, [Token, Person], Sealed);
people_open(<<"grants">>, Seal, [Entity, Person, Role, Sealed]) ->
    people_unseal(Seal, <<"grant">>, [Entity, Person, Role], Sealed);
people_open(<<"grant_history">>, Seal, [_, Entity, Person, Role, Actor, Sealed]) ->
    people_unseal(Seal, <<"history">>, [Entity, Person, Role, Actor], Sealed).

people_where(Table, Row) ->
    Names = case Table of
        <<"tokens">> -> [<<"token">>];
        <<"grants">> -> [<<"entity_key">>, <<"person">>];
        <<"grant_history">> -> [<<"at">>, <<"entity_key">>, <<"person">>];
        <<"ledger">> -> [<<"request_id">>]
    end,
    Tests = [[Name, <<"='">>, case Name of
                 <<"at">> -> Value;
                 _ -> [<<"\\x">>, binary:encode_hex(Value, lowercase)]
             end, <<"'">>] || {Name, Value} <- lists:zip(Names, lists:sublist(Row, length(Names)))],
    iolist_to_binary([Table, <<" WHERE ">>, lists:join(<<" AND ">>, Tests)]).

%% The old key made every index and every seal of these rows. Open each one with it
%% and seal it with the new one. The caller holds all tables until its commit.
pg_old_keys(#{people := true}, Ns, Policy) -> people_keys(Ns, Policy);
pg_old_keys(_, Ns, Policy) -> pg_keys(Ns, Policy).

people_tables(Schema, #{people := true}) ->
    [[<<", ">>, Schema, $., Table] || Table <- [<<"people">>, <<"tokens">>, <<"grants">>, <<"grant_history">>]];
people_tables(_, _) -> [].

people_rotate(Conn, Schema, Old, #{people := true} = New) ->
    #{rows := Parts} = pg_query(Conn, <<
        "SELECT c.relname FROM pg_catalog.pg_inherits i JOIN pg_catalog.pg_class c ON c.oid=i.inhrelid "
        "JOIN pg_catalog.pg_class h ON h.oid=i.inhparent JOIN pg_catalog.pg_namespace n ON n.oid=h.relnamespace "
        "WHERE n.nspname=$1 AND h.relname='grant_history' ORDER BY c.relname"
    >>, [Schema]),
    Bad = lists:append([people_reseal(Conn, Schema, Kind, Table, Old, New) || {Kind, Table} <-
        [{<<"tokens">>, <<"tokens">>}, {<<"grants">>, <<"grants">>}
         | [{<<"grant_history">>, Part} || [Part] <- Parts]]]),
    lists:foreach(fun(First) -> people_count(Conn, Schema, First) end, lists:seq(0, 255)),
    Bad;
people_rotate(_, _, _, _) -> [].

people_reseal(Conn, Schema, Kind, Table, Old, New) ->
    %% The old values that find a row, and the new ones. A partition of the history has
    %% no key, and no policy that would keep PostgreSQL from going straight to a place.
    {Place, Find, Set, Count} = case Kind of
        <<"tokens">> -> {fun([Token | _]) -> [Token] end, <<"t.token=x.a">>,
                         <<"token=x.b, person=x.c, sealed=x.d">>, 4};
        <<"grants">> -> {fun([Entity, Person | _]) -> [Entity, Person] end,
                         <<"t.entity_key=x.a AND t.person=x.b">>,
                         <<"entity_key=x.c, person=x.d, sealed=x.e">>, 5};
        <<"grant_history">> -> {none, <<"t.ctid=x.a::tid">>,
                                <<"entity_key=x.b, person=x.c, sealed=x.d, actor=x.e">>, 5}
    end,
    Letters = lists:sublist([<<"a">>, <<"b">>, <<"c">>, <<"d">>, <<"e">>], Count),
    Types = [case {Place, N} of {none, 1} -> <<"text">>; _ -> <<"bytea">> end || N <- lists:seq(1, Count)],
    Arrays = [[<<"unnest($">>, integer_to_binary(N), <<"::">>, Type, <<"[])">>] || {N, Type} <- lists:enumerate(Types)],
    Update = iolist_to_binary([<<"UPDATE ">>, Schema, $., Table, <<" AS t SET ">>, Set, <<" FROM ROWS FROM (">>,
        lists:join($,, Arrays), <<") AS x(">>, lists:join($,, Letters), <<") WHERE ">>, Find]),
    From = <<"ctid::text, ", (people_columns(Kind))/binary, " FROM ", Schema/binary, ".", Table/binary>>,
    people_walk(Conn, 1000, From, fun(Rows, Bad) ->
        {Good, Unread} = lists:partition(fun({_, _, Open}) -> Open =/= invalid end,
            [{At, Row, people_open(Kind, Old, Row)} || [At | Row] <- Rows]),
        Next = [case Place of none -> [At]; _ -> Place(Row) end ++ people_renew(Kind, New, Row, Open)
                || {At, Row, Open} <- Good],
        Size = length(Next),
        #{num_rows := Size} = pg_cached(Conn, <<"aiv_reseal">>, Update,
            [[lists:nth(N, Values) || Values <- Next] || N <- lists:seq(1, Count)]),
        Bad ++ [people_where(Kind, Row) || {_, Row, _} <- Unread]
    end, []).

people_renew(<<"tokens">>, New, _, {Digest, Subject}) ->
    Token = crypto:hash(sha256, people_token(New, Digest)),
    Person = people_index(New, Subject),
    [Token, Person, people_seal(New, <<"token">>, [Token, Person], Digest, Subject)];
people_renew(<<"grants">>, New, [_, _, Role, _], {Key, Subject}) ->
    Entity = seal_index(New, <<"entity">>, Key),
    Person = people_index(New, Subject),
    [Entity, Person, people_seal(New, <<"grant">>, [Entity, Person, Role], Key, Subject)];
people_renew(<<"grant_history">>, New, [_, _, _, Role, _, _], {Key, Names}) ->
    [Subject, Actor] = binary:split(Names, <<0>>),
    Entity = seal_index(New, <<"entity">>, Key),
    [Person, Index] = [people_index(New, Name) || Name <- [Subject, Actor]],
    [Entity, Person, people_seal(New, <<"history">>, [Entity, Person, Role, Index], Key, Names), Index].

%% A row of a person holds an index and a count, and no name. The new tokens and
%% the records say both. A part at a time keeps each statement short.
people_count(Conn, Schema, First) ->
    Range = [<<First, 0:248>>, <<First, -1:248>>],
    pg_cached(Conn, <<"aiv_count_old">>, <<"DELETE FROM ", Schema/binary, ".people WHERE person>=$1 AND person<=$2">>, Range),
    pg_cached(Conn, <<"aiv_count_new">>, <<
        "INSERT INTO ", Schema/binary, ".people (person, owned) "
        "SELECT x.person, pg_catalog.sum(x.n)::integer FROM ("
        "SELECT person, 0 AS n FROM ", Schema/binary, ".tokens WHERE person>=$1 AND person<=$2 "
        "UNION ALL SELECT person, 1 FROM ", Schema/binary, ".grants "
        "WHERE person>=$1 AND person<=$2 AND role=3) AS x GROUP BY x.person"
    >>, Range).

%% One line for each person who has a token or records. The name comes from a token
%% or from a grant, because the row of a person has none.
people_list(Name) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Name),
        Schema = pg_schema(Ns),
        Pool = pg_connect("AIV_ADMIN_DATABASE_URL"),
        {ok, ok} = pg_transaction(Pool, fun(Conn) ->
            pg_snapshot(Conn, Schema),
            {_, Seal} = pg_storage(Conn, Ns),
            pg_check_policy(Conn, pg_policy(Ns, Seal)),
            _ = pg_contract(Conn, Schema, Seal, <<"repeatable read">>),
            people_list(Conn, Schema, Seal, <<0:256>>)
        end, [{timeout, infinity}]),
        <<>>
    end).

people_list(Conn, Schema, Seal, After) ->
    #{rows := Rows} = pg_query(Conn, <<
        "SELECT p.person, p.owned, (SELECT pg_catalog.count(*) FROM ", Schema/binary, ".tokens AS c "
        "WHERE c.person=p.person), t.token, t.sealed, g.entity_key, g.role, g.sealed "
        "FROM (SELECT person, owned FROM ", Schema/binary, ".people WHERE person>$1 "
        "ORDER BY person LIMIT 500) AS p "
        "LEFT JOIN LATERAL (SELECT token, sealed FROM ", Schema/binary, ".tokens "
        "WHERE person=p.person LIMIT 1) AS t ON true "
        "LEFT JOIN LATERAL (SELECT entity_key, role, sealed FROM ", Schema/binary, ".grants "
        "WHERE person=p.person ORDER BY seq LIMIT 1) AS g ON true ORDER BY p.person"
    >>, [After]),
    ok = file:write(standard_io, [people_line(Seal, Row) || Row <- Rows]),
    case Rows of
        [] -> ok;
        _ -> people_list(Conn, Schema, Seal, hd(lists:last(Rows)))
    end.

people_line(Seal, [Person, Owned, Tokens, Token, Sealed, Entity, Role, Grant]) ->
    Found = [Subject || {_, Subject} <- [
        Token =/= nil andalso people_unseal(Seal, <<"token">>, [Token, Person], Sealed),
        Entity =/= nil andalso people_unseal(Seal, <<"grant">>, [Entity, Person, Role], Grant)]],
    Subject = case Found of [First | _] -> First; [] -> null end,
    [encode_reply(#{<<"person">> => Subject, <<"tokens">> => Tokens, <<"records">> => Owned}), $\n].
-else.
pg_storage(_Conn, Ns) -> {pg_schema(Ns), pg_keys(Ns, aiv_storage())}.
pg_policy(Ns, _) -> pg_policy_query(Ns).
pg_requests(Pool, _) -> Pool.
people_timed(Db) -> Db.
people_verify(_, _) -> [].
people_records(_, _, _, [], Walk) -> Walk().
pg_old_keys(_, Ns, Policy) -> pg_keys(Ns, Policy).
people_tables(_, _) -> [].
people_rotate(_, _, _, _) -> [].
people_apply(_, _, _, _) -> throw(aiv_invalid).
people_knows(_, _) -> false.
-endif.
