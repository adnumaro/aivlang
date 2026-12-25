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
people_keys(Ns) ->
    Shape = aiv_people_shape(),
    Seal = seal_keys(<<"postgres", Ns/binary>>, aiv_storage(), Shape),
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

people_after(_, _, <<>>, First) -> First;
people_after(Seal, Bound, Position, First) ->
    Size = byte_size(First),
    try people_decrypt(Seal, <<"position">>, Bound, binary:decode_hex(Position)) of
        <<Bytes:Size/binary>> -> Bytes;
        _ -> throw(aiv_invalid)
    catch error:badarg -> throw(aiv_invalid) end.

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

people_latest(Schema) ->
    <<" LEFT JOIN LATERAL (SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
      ".ledger WHERE entity_key=g.entity_key ORDER BY revision DESC LIMIT 1) AS latest ON true">>.

people_select({postgres, Pool, {Schema, Seal}}, Digest, Name, Fields, Joins, Params) ->
    Token = people_token(Seal, Digest),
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
    gate_require(Person =/= nil),
    Stored = crypto:hash(sha256, Token),
    case people_unseal(Seal, <<"token">>, [Stored, Person], Sealed) of
        {Digest, Subject} ->
            Self = #{name => Subject, person => Person, sealed => Sealed, token => Token},
            {Self, [lists:nthtail(16, Row) || Row <- Rows]};
        _ -> throw(aiv_denied)
    end.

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
people_apply({write, #{<<"key">> := Key, <<"version">> := V, <<"id">> := Id} = Command},
             Ns, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    gate_require(V > 0),
    Request = people_request(Key, Id),
    {Self, Previous, Prior} = people_record(Live, Digest, Key, Request),
    #{name := Subject, role := Role, grant := Grant} = Self,
    gate_writer(Role, Command),
    Bound = Command#{<<"id">> := Request, <<"actor">> => gate_ref(Ns, Key, Subject)},
    case {Prior, Previous} of
        {Bound, _} -> {receipt(Command), replay};
        {none, {V, Value}} ->
            ok = gate_vote(Command, Value),
            [Index, Entity, Revision, Frame] = people_frame(Seal, Bound),
            Done = people_call(Live, Self, <<"aiv_people_write">>,
                <<Schema/binary, ".write($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)">>,
                [Entity, Grant, 3, Index, Revision, Frame]),
            case Done of
                Revision -> {receipt(Command), commit};
                nil -> people_again(Live, Digest, Command, Bound, aiv_denied)
            end;
        _ -> throw(aiv_denied)
    end;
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
people_apply({collection, After, Limit}, _, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    <<From:64>> = people_after(Seal, <<"list">>, After, <<0:64>>),
    {#{name := Subject, person := Person}, Rows} = people_select(Live, Digest, <<"aiv_people_list">>,
        <<", m.entity_key, m.role, m.seq, m.sealed, l.revision">>,
        <<" LEFT JOIN LATERAL (", (people_walk_sql(Schema, <<"g.person=t.person">>, <<"g.person=w.person">>,
                                                   <<"seq">>, <<"$2">>, <<"$3">>))/binary,
          ") AS m ON true LEFT JOIN LATERAL (SELECT revision FROM ", Schema/binary,
          ".ledger WHERE entity_key=m.entity_key ORDER BY revision DESC LIMIT 1) AS l ON true "
          "ORDER BY m.seq">>,
        [From, Limit + 1]),
    {Page, Next} = people_page(Rows, Limit, fun([_, _, Seq | _]) ->
        people_position(Seal, <<"list">>, <<Seq:64>>)
    end),
    Items = lists:flatmap(fun([Entity, Number, _, Sealed, Revision]) ->
        case people_unseal(Seal, <<"grant">>, [Entity, Person, Number], Sealed) of
            {Key, Subject} when Revision =/= nil -> [#{<<"key">> => Key, <<"version">> => Revision}];
            _ -> []
        end
    end, Page),
    {#{<<"items">> => Items, <<"next">> => Next}, read};
people_apply({people, Key, After, Limit}, _, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    Entity = seal_index(Seal, <<"entity">>, Key),
    From = people_after(Seal, Entity, After, <<0:256>>),
    {Self, [[Number, Sealed | _] | _] = Rows} = people_select(Live, Digest, <<"aiv_people_of">>,
        <<", g.role, g.sealed, m.person, m.role, m.sealed">>,
        <<(people_grant(Schema))/binary, " LEFT JOIN LATERAL (",
          (people_walk_sql(Schema, <<"g.entity_key=$2">>, <<"g.entity_key=$2">>,
                           <<"person">>, <<"$3">>, <<"$4">>))/binary,
          ") AS m ON true ORDER BY m.person">>,
        [Entity, From, Limit + 1]),
    #{role := Role} = people_mine(Seal, Key, Self, Number, Sealed),
    gate_require(people_shares(Role)),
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
        _ -> throw(Refusal)
    end.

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

%% An audit opens the seal of every token and every grant.
people_verify(Conn, {Schema, #{people := true} = Seal}) ->
    people_walk(Conn, <<"token, person, sealed FROM ", Schema/binary, ".tokens">>,
        fun([Token, Person, Sealed]) ->
            {_, _} = people_unseal(Seal, <<"token">>, [Token, Person], Sealed)
        end),
    people_walk(Conn, <<"entity_key, person, role, sealed FROM ", Schema/binary, ".grants">>,
        fun([Entity, Person, Role, Sealed]) ->
            {_, _} = people_unseal(Seal, <<"grant">>, [Entity, Person, Role], Sealed)
        end);
people_verify(_, _) -> ok.

people_walk(Conn, From, Check) ->
    pg_query(Conn, <<"DECLARE aiv_people NO SCROLL CURSOR FOR SELECT ", From/binary>>, []),
    people_fetch(Conn, Check).

people_fetch(Conn, Check) ->
    case pg_query(Conn, <<"FETCH FORWARD 1000 FROM aiv_people">>, []) of
        #{rows := []} -> pg_query(Conn, <<"CLOSE aiv_people">>, []), ok;
        #{rows := Rows} -> lists:foreach(Check, Rows), people_fetch(Conn, Check)
    end.
-else.
pg_storage(_Conn, Ns) -> {pg_schema(Ns), pg_keys(Ns, aiv_storage())}.
pg_policy(Ns, _) -> pg_policy_query(Ns).
pg_requests(Pool, _) -> Pool.
people_timed(Db) -> Db.
people_verify(_, _) -> ok.
people_apply(_, _, _, _) -> throw(aiv_invalid).
-endif.
