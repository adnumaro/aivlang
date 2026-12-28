%% A service that keeps its people, their grants and its kinds of record as rows of its
%% namespace. The Kit defines AIV_KINDS for it and generates kinds/0, kind/1, kind_vote/4,
%% kind_ask/2, kind_run/6, kind_query/2, kind_answer/4 and gate_digest/0 (tools/cli/src/kinds.rs).
%% Another service reads its people from a file of the operator (access.hrl).
%%
%% A record is known by the TAG of its kind and its key. The tag has the name of the kind and a
%% digest of its type, so a kind with another type has other names for its records.
%% A person has the highest of their role on the record and those on the records above it, where
%% an owner counts as an editor.
%%
%% A person is a random number. Every table has that number, and only their row in `keys` has their
%% name (seal.hrl). So another name changes one row, and a name that is free again leads to nothing
%% of whoever had it. PostgreSQL finds the row of a name by a keyed digest. No seal covers that
%% column, so whoever looks for a name compares the one inside.
-ifdef(AIV_KINDS).
-define(ACTION(Payload), people_action(Payload)).

%% The records that one operation can be given, or one statement can be asked for.
-define(PEOPLE_GIVEN, 100).
%% How often a change is computed again because something that it rests on has changed.
-define(PEOPLE_TRIES, 3).
%% The start needs the time of a whole audit. The requests get connections on which
%% PostgreSQL ends each statement.
-define(PEOPLE_LIMIT, 1500).
-define(PEOPLE_REQUEST, 5000).

%% Refuse a file, so that nobody believes that it says who may do what.
gate_start({postgres, _, {<<"aiv_tx_", Ns/binary>>, _}} = Db) ->
    false = os:getenv("AIV_IDENTITY_FILE"),
    {people, Ns, Db}.

gate_authorized(Digest, Action, {people, Ns, Db}) -> Action(Ns, Digest, people_timed(Db)).

%% Only the router and the pages make an intent. A line on the pipe of a program is none.
people_action(Intent) when is_tuple(Intent) ->
    fun(Ns, Digest, Live) ->
        try people_apply(Intent, Ns, Digest, Live)
        catch throw:{aiv_many, Many} ->
            {Kind, What} = case Intent of
                {operation, Of, Name, _, _, _, _} -> {Of, Name};
                _ -> {element(2, Intent), atom_to_binary(element(1, Intent))}
            end,
            throw({aiv_many, #{event => too_many_records, operation => <<Kind/binary, ".", What/binary>>, records => Many, limit => ?PEOPLE_GIVEN}})
        end
    end;
people_action(_) -> error(no_intent).

record_action(Intent) -> people_action(Intent).

%% The operator reads which operation wanted more records than the host gives to one.
gate_told(Event) -> request_event(Event).

%% What everybody may see is the same on a page and in JSON.
gate_visits({read, Kind, _}) -> people_open(Kind);
gate_visits({keys, public, Kind, _, _, _}) -> people_open(Kind);
gate_visits(_) -> false.

people_open(Kind) -> maps:get(reads, kind(Kind)) =:= public.
record_writes(Kind, Role) -> people_height(Role) >= maps:get(least, kind(Kind)).

%% Whether somebody with this role may give these fields another value: only ones that they read.
record_changes(Kind, Role, Names) -> [] =:= [Name || Name <- people_hidden(kind(Kind), Role), lists:member(Name, Names)].

%% Whether everybody whom the service knows may have a record of their own of this kind.
record_owns(Kind) -> maps:get(owned, kind(Kind)) > 0.

%% Whether somebody with this role on the record above, which they see, creates one in it.
record_grows(Kind, Role) ->
    #{owned := Most, least := Least} = kind(Kind),
    Most > 0 orelse min(people_height(Role), 2) >= Least.

%% Only open_frame reads a stored command. No client sends these fields.
gate_stored(#{<<"actor">> := Actor, <<"kind">> := Tag, <<"made">> := [Author, Created], <<"asked">> := Asked} = Stored) ->
    [match = hex(Value) || Value <- [Actor, Author, Asked]],
    true = is_binary(Tag) andalso is_integer(Created),
    {write, _} = validate_write(maps:without([<<"actor">>, <<"kind">>, <<"made">>, <<"asked">>], Stored)),
    ok.

pg_requests({aiv_pg, First, _}, _) ->
    true = unlink(First),
    true = exit(First, kill),
    pg_driver([{statement_limit, ?PEOPLE_LIMIT} | pg_options("AIV_DATABASE_URL")]).

%% All statements of a request share its time, with the wait for a connection.
people_timed({postgres, Pool, Storage}) ->
    {postgres, {Pool, erlang:monotonic_time(millisecond) + ?PEOPLE_REQUEST}, Storage}.

people_query({{aiv_pg, Pool, _}, Deadline}, Name, Sql, Params) ->
    Left = Deadline - erlang:monotonic_time(millisecond),
    true = Left > ?PEOPLE_LIMIT,
    pg_cached({aiv_pg, Pool, Left}, Name, Sql, Params).

%% The confirmation of the key, and the row of each kind for the operator to activate. The Kit looks
%% for the people whom the operator names by the digests that it gets here.
people_check(Name, People) ->
    seal_admin(fun() ->
        {Told, Seal} = pg_given(pg_namespace(Name)),
        json:encode(Told#{kinds => [people_kind(Seal, kind(Own)) || Seal =/= none, Own <- kinds()],
                          names => [binary:encode_hex(people_index(Seal, list_to_binary(One))) || Seal =/= none, One <- People]})
    end).

people_kind(Seal, #{name := Name, tag := Tag, type := Type, reads := Most, least := Least, share := Share, owned := Owned} = K) ->
    Number = people_number(Seal, Tag),
    #{name => Name, open => Most =:= public, kind => Number, parent => people_upper(Seal, K), lowest => Least, share => Share, owned => Owned,
      said => binary:encode_hex(people_says(Seal, K)),
      sealed => binary:encode_hex(people_seal(Seal, <<"kind">>, [<<Number:64>>], Tag, Type))}.

%% What the table has about a record of this kind that follows from its value, as a digest: only
%% another one means that the records have to be read again.
people_says(_, #{key := none, says := When}) when map_size(When) =:= 0 -> <<>>;
people_says(Seal, #{key := Field, says := When}) ->
    seal_index(Seal, <<"said">>, seal_form({Field, When})).

people_upper(_, #{within := none}) -> 0;
people_upper(Seal, #{within := {_, Above}}) -> people_number(Seal, maps:get(tag, kind(Above))).

%% A kind is a number in the tables, and nobody without the key learns its name from it.
people_number(Seal, Tag) ->
    <<Number:64/signed, _/binary>> = seal_index(Seal, <<"kind">>, Tag),
    case Number of 0 -> 1; _ -> Number end.

%% What the database has of the kinds that these forms do not have as they are: those without a
%% form, and of the others what a value can no longer say.
people_kinds(Name) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Name),
        Schema = pg_schema(Ns),
        Pool = pg_connect("AIV_ADMIN_DATABASE_URL"),
        {ok, Result} = pg_transaction(Pool, fun(Conn) ->
            pg_snapshot(Conn, Schema),
            pg_audit(Conn, Ns),
            {_, Seal} = pg_storage(Conn, Ns),
            _ = pg_contract(Conn, Schema, Seal, <<"repeatable read">>),
            #{rows := Rows} = pg_query(Conn, <<
                "SELECT c.kind, c.sealed, (SELECT pg_catalog.count(*) FROM ", Schema/binary,
                ".records AS r WHERE r.kind=c.kind) FROM ", Schema/binary, ".kinds AS c ORDER BY c.kind"
            >>, []),
            Own = #{people_number(Seal, Tag) => Type || Name0 <- kinds(), #{tag := Tag, type := Type} <- [kind(Name0)]},
            [people_differs(Seal, Own, Row) || Row <- Rows]
        end, [{timeout, infinity}]),
        json:encode([One || One <- Result, One =/= same])
    end).

people_differs(Seal, Own, [Number, Sealed, Records]) ->
    {Tag, Type} = people_unseal(Seal, <<"kind">>, [<<Number:64>>], Sealed),
    [Name | _] = binary:split(Tag, <<" ">>),
    Lines = fun(Text) -> binary:split(Text, <<"\n">>, [global]) end,
    case Own of
        #{Number := Type} -> same;
        #{Number := Now} ->
            #{kind => Number, name => Name, records => Records, lost => Lines(Type) -- Lines(Now), new => Lines(Now) -- Lines(Type)};
        _ -> #{kind => Number, name => Name, records => Records}
    end.

%% The operator writes these rows with the deployment login: a token, a record with its owner, and
%% before them the person, if nobody has the name yet. The fingerprint of a token arrives in the
%% input, never as an argument.
people_row(Name, Person) ->
    people_with(Name, fun(Seal) ->
        {Number, Told} = people_meant(Seal, Person),
        {ok, Line} = file:read_line(standard_io),
        Digest = string:trim(Line),
        match = hex(Digest),
        Token = crypto:hash(sha256, people_token(Seal, Digest)),
        Told#{token => binary:encode_hex(Token), sealed => binary:encode_hex(people_token_seal(Seal, Token, Number, Digest))}
    end).

%% A record that the operator starts, for the person who owns it, or in development for others.
people_start(Name, Person, Kind, Key, Number) ->
    people_with(Name, fun(Seal) ->
        {Who, Told} = people_meant(Seal, Person),
        [Own, Text] = [list_to_binary(One) || One <- [Kind, Key]],
        match = web_key(Text),
        #{within := none, tag := Tag} = K = kind(Own),
        {Entity, Whole, Role, Hex} = {people_entity(Seal, K, Text), people_name(K, Text), list_to_integer(Number), fun binary:encode_hex/1},
        [History, At] = people_change(Seal, Whole, Entity, Who, Who, Role),
        Told#{
            entity => Hex(Entity), kind => people_number(Seal, Tag),
            record => Hex(people_line_seal(Seal, Entity, people_number(Seal, Tag), <<>>, [], false, Whole, [])),
            grant => Hex(people_role_seal(Seal, [Entity, Who, Role, people_number(Seal, Tag), <<>>], Whole)), role => Role,
            history => Hex(History), at => At
        }
    end).

%% The row of somebody who gets another name. Nothing else of them changes.
people_renamed(Name, Old, Next) ->
    people_with(Name, fun(Seal) ->
        New = list_to_binary(Next),
        match = identifier(New),
        {Person, #{held := Keys}} = people_meant(Seal, Old),
        people_row_told(Person, people_held(Seal, Person, seal_called(Keys, New)))
    end).

%% With the keys of the namespace in the first line of the input.
people_with(Name, Fun) ->
    seal_admin(fun() ->
        {#{proof := <<_/binary>>}, Seal} = pg_given(pg_namespace(Name)),
        json:encode(try maps:remove(held, Fun(Seal)) catch throw:{aiv_refused, Why} -> #{refused => Why} end)
    end).

%% Whom the operator means. The next line of the input has the row that the Kit has found by the
%% digest of the name, or nothing if nobody has it. Then this makes somebody who has.
people_meant(Seal, Text) ->
    Name = list_to_binary(Text),
    match = identifier(Name),
    {ok, Line} = file:read_line(standard_io),
    case [binary:decode_hex(Hex) || Hex <- string:lexemes(string:trim(Line), " ")] of
        [] -> {Person, Row} = people_new(Seal, Name), {Person, people_row_told(Person, Row)};
        [<<2, Person:16/binary>> | Row] ->
            case people_who(Seal, Person, Row) of
                #{name := Name, held := Keys} -> {Person, #{person => binary:encode_hex(Person), held => Keys}};
                _ -> throw({aiv_refused, closed})
            end
    end.

people_row_told(Person, Row) ->
    [Mark, Sealed, Index] = [binary:encode_hex(One) || One <- Row],
    #{person => binary:encode_hex(Person), new => #{mark => Mark, sealed => Sealed, name => Index}}.

people_index(Seal, Name) -> seal_index(Seal, <<"person">>, Name).
people_token(Seal, Digest) -> seal_index(Seal, <<"token">>, Digest).

%% Somebody who is not there yet, and the row of `keys` that puts them there.
people_new(Seal, Name) ->
    Person = crypto:strong_rand_bytes(16),
    {Person, people_held(Seal, Person, seal_somebody(Seal, Name))}.

%% `mark`, `sealed` and `name` of a row.
people_held(#{wraps := Wraps} = Seal, Person, Keys) ->
    seal_wrap(Wraps, seal_person(Person), Keys) ++ [people_index(Seal, maps:get(name, seal_who(Keys)))].

%% Who has this number. Without a row nobody has, and neither if somebody has changed it.
people_who(_, _, [nil, nil]) -> closed;
people_who(#{wraps := Wraps}, Person, Row) ->
    case seal_unwrap(Wraps, seal_person(Person), Row) of
        [_ | _] = Keys -> (seal_who(Keys))#{person => Person, held => Keys};
        Why -> Why
    end.

%% The same for a request. The operator learns which row it is, and nobody else that there is one.
people_somebody(Seal, Person, Row) ->
    case people_who(Seal, Person, Row) of
        #{} = Who -> maps:remove(held, Who);
        Why -> people_damaged(case Why of closed -> changed_row; _ -> Why end, <<"keys">>, [seal_person(Person)])
    end.

%% Another root wraps the row, or it does not say what it should. Either way it is damage and no
%% refusal: this gives nothing to anybody.
people_damaged(Event, Table, Row) ->
    request_event(#{event => Event, row => people_where(Table, Row)}),
    error(Event).

%% The number of whoever has this name, and what the database needs to put them there if nobody
%% has it.
people_called({postgres, Pool, {Schema, Seal}}, Name) ->
    case people_query(Pool, <<"aiv_people_called">>, <<
        "SELECT holder, mark, sealed FROM ", Schema/binary, ".keys WHERE name=$1 AND pg_catalog.octet_length(name)=32"
    >>, [people_index(Seal, Name)]) of
        #{rows := []} -> people_new(Seal, Name);
        #{rows := [[<<2, Person:16/binary>> = Holder | Row]]} ->
            case people_somebody(Seal, Person, Row) of
                #{name := Name} -> {Person, [<<>>, <<>>, <<>>]};
                _ -> people_damaged(changed_row, <<"keys">>, [Holder])
            end
    end.

%% The whole name of a record: its kind with its type, and its key.
people_name(#{tag := Tag}, Key) -> <<Tag/binary, 0, Key/binary>>.
people_entity(Seal, K, Key) -> seal_index(Seal, <<"entity">>, people_name(K, Key)).

%% The name for people that a record has among those in the same one. PostgreSQL gets a keyed
%% digest that holds the kind and the parent too, so it cannot tell that two names are equal.
people_label(_, #{key := none}, _, _) -> <<>>;
people_label(Seal, #{key := Field} = K, Parent, Value) ->
    case Value of #{Field := <<_, _/binary>> = Text} -> people_labelled(Seal, K, Parent, Text); _ -> <<>> end.

people_labelled(Seal, #{tag := Tag}, Parent, Text) -> seal_index(Seal, <<"name">>, [Tag, Parent, Text]).

%% A seal covers the kind of the row, its indexes and its role. A copy in another
%% row does not open. The names inside are for the service only.
people_seal(Seal, Kind, Bound, First, Second) ->
    seal_row(Seal, Kind, Bound, <<(byte_size(First)):16, First/binary, Second/binary>>).

people_unseal(Seal, Kind, Bound, Sealed) ->
    case seal_row_open(Seal, Kind, Bound, Sealed) of
        <<Size:16, First:Size/binary, Second/binary>> -> {First, Second};
        _ -> invalid
    end.

%% Where a page ends, in a form that tells nothing about the other rows. The same place has the
%% same text, or a page with a link to the next one would differ each time and a browser would
%% never hear that it has the page already. It tells whether two pages end with the same row,
%% which both of them show.
people_position(Seal, Bound, Bytes) ->
    base64:encode(seal_same(Seal, <<"position">>, Bound, Bytes), #{mode => urlsafe, padding => false}).

%% Where a record lies: its own name and those of the records above it, the outermost first. The
%% seal covers whether everybody may see it too, so it is made again when that changes.
people_line_seal(Seal, Entity, Number, Parent, Above, Shown, Whole, Names) ->
    Rest = iolist_to_binary([[<<(byte_size(One)):16>>, One] || One <- Names]),
    people_seal(Seal, <<"record">>, people_line_bound(Entity, Number, Parent, Above, Shown), Whole, Rest).

people_line(Seal, [Entity, Number, Parent, Above, Shown, Sealed]) ->
    case people_unseal(Seal, <<"record">>, people_line_bound(Entity, Number, Parent, Above, Shown), Sealed) of
        {Whole, Rest} -> {Whole, [One || <<Size:16, One:Size/binary>> <= Rest]};
        invalid -> invalid
    end.

people_line_bound(Entity, Number, Parent, Above, Shown) ->
    [Entity, <<Number:64>>, case Shown of true -> <<1>>; false -> <<0>> end, Parent, Above].

%% A role: on which record, of whom and which one, and of which kind that record is and where it
%% lies, because the lists of a person go by these two. Inside is the whole name of the record.
people_role_seal(Seal, Row, Whole) -> seal_row(Seal, <<"grant">>, people_role_bound(Row), Whole).
people_role_open(Seal, Row, Sealed) -> seal_row_open(Seal, <<"grant">>, people_role_bound(Row), Sealed).
people_role_bound([Entity, Person, Role, Number, Parent]) -> [Entity, Person, <<Role:64>>, <<Number:64>>, Parent].

%% A token: of whom. Inside is the digest of the token, from which another key makes another row.
people_token_seal(Seal, Token, Person, Digest) -> seal_row(Seal, <<"token">>, [Token, Person], Digest).
people_token_open(Seal, Token, Person, Sealed) -> seal_row_open(Seal, <<"token">>, [Token, Person], Sealed).

%% The record in which one lies.
people_parent([]) -> <<>>;
people_parent(Above) -> lists:last(Above).

%% A position of another key opens nothing. Ask for the first page anyway, and say
%% so only to somebody who may see that page.
people_after(_, _, <<>>, First) -> {known, First};
people_after(Seal, Bound, Position, First) ->
    Size = byte_size(First),
    try seal_same_open(Seal, <<"position">>, Bound, base64:decode(Position, #{mode => urlsafe, padding => false})) of
        <<Bytes:Size/binary>> -> {known, Bytes};
        _ -> {unknown, First}
    catch error:_ -> {unknown, First} end.

people_position_known(known) -> ok;
people_position_known(unknown) -> throw(aiv_position).

%% Step along an index, one row at a time from the position. PostgreSQL expects few
%% rows when most records or people have few. It could then read and sort all of
%% them, also where there are many. For a single next row the index always wins.
%% $4 is the position and $5 the number of rows.
people_walk_sql(Schema, Table, First, Next, Newest) ->
    {By, Way} = case Newest of true -> {<<"<">>, <<" DESC">>}; false -> {<<">">>, <<>>} end,
    Row = <<"SELECT g.* FROM ", Schema/binary, ".", Table/binary, " AS g WHERE ">>,
    One = <<" ORDER BY g.seq", Way/binary, " LIMIT 1">>,
    <<"WITH RECURSIVE w AS ((", Row/binary, First/binary, " AND g.seq", By/binary, "$4", One/binary,
      ") UNION ALL SELECT n.* FROM w CROSS JOIN LATERAL (", Row/binary, Next/binary,
      " AND g.seq", By/binary, "w.seq", One/binary, ") AS n) SELECT entity_key AS entity, seq AS ord FROM w LIMIT $5">>.

people_role(1) -> member;
people_role(2) -> editor;
people_role(3) -> owner.

people_height(denied) -> 0;
people_height(public) -> 0;
people_height(member) -> 1;
people_height(editor) -> 2;
people_height(owner) -> 3.

%% One row even for an unknown token, so that a missing contract is a failure and
%% never looks like an empty answer.
-define(PEOPLE_HOLDER, "'\\x02'::bytea || person AS holder").
people_from(Schema) ->
    <<" FROM ", Schema/binary, ".contract AS k LEFT JOIN LATERAL (SELECT person, sealed, ", ?PEOPLE_HOLDER, " FROM ", Schema/binary,
      ".tokens WHERE token=pg_catalog.sha256($1) LIMIT 1) AS t ON true", (people_row_of(Schema, <<"t">>, <<"who">>))/binary>>.

%% The row in `keys` of a person whom a subquery with a limit has found, and there the column that
%% finds it. With `||` in the condition itself PostgreSQL would read all of `keys` each time: under
%% row security only an operator that cannot leak a value reaches the index, and this one could.
people_row_of(Schema, From, As) ->
    <<" LEFT JOIN LATERAL (SELECT mark, sealed FROM ", Schema/binary, ".keys WHERE holder=", From/binary,
      ".holder LIMIT 1) AS ", As/binary, " ON true">>.

%% The best role of this person on the record of `r` or on one above it. An owner above is an
%% editor here, and the host works that out again from the row.
people_best(Schema) ->
    %% One lookup for each record. With a list of them in one condition PostgreSQL can read
    %% every role that the person has anywhere, and somebody can own many records.
    <<" LEFT JOIN LATERAL (SELECT o.entity_key, o.role, o.kind, o.parent, o.sealed FROM pg_catalog.unnest(r.above || r.entity_key) AS e(entity) "
      "CROSS JOIN LATERAL (SELECT entity_key, role, kind, parent, sealed FROM ", Schema/binary, ".grants "
      "WHERE entity_key=e.entity AND person=t.person LIMIT 1) AS o "
      "ORDER BY CASE WHEN o.entity_key=r.entity_key THEN o.role ELSE LEAST(o.role,2) END DESC LIMIT 1) AS g ON true">>.

%% Every record of `m` with where it lies, the role of this person and its latest version. For
%% somebody without a role it brings the rows of the records above too, each as one byte for
%% whether everybody may see it and then its seal. The host opens those before it believes them.
people_whole(Schema) ->
    <<" LEFT JOIN LATERAL (SELECT entity_key, kind, parent, above, shown, sealed FROM ", Schema/binary,
      ".records WHERE entity_key=m.entity LIMIT 1) AS r ON true", (people_best(Schema))/binary,
      " LEFT JOIN LATERAL (SELECT pg_catalog.array_agg(pg_catalog.set_byte('\\x00'::bytea, 0, p.shown::integer) || p.sealed ORDER BY e.n) AS lines "
      "FROM pg_catalog.unnest(r.above) WITH ORDINALITY AS e(entity, n) CROSS JOIN LATERAL (SELECT shown, sealed FROM ", Schema/binary,
      ".records WHERE entity_key=e.entity LIMIT 1) AS p WHERE g.entity_key IS NULL) AS u ON true"
      " LEFT JOIN LATERAL (SELECT " ?AIV_COLUMNS " FROM ", Schema/binary,
      ".ledger WHERE entity_key=r.entity_key ORDER BY revision DESC LIMIT 1) AS latest ON true">>.

-define(PEOPLE_WHOLE, "r.entity_key, r.kind, r.parent, r.above, r.shown, r.sealed, u.lines, g.entity_key, g.role, g.kind, g.parent, g.sealed, " ?AIV_LATEST).

%% No row of a token has the digest of no bytes, so nobody is there without one.
people_select(Live, none, Name, Fields, Joins, Params) ->
    {_, Rows} = people_ask(Live, <<>>, Name, Fields, Joins, Params),
    {nobody, Rows};
people_select({postgres, _, {_, Seal}} = Live, Digest, Name, Fields, Joins, Params) ->
    Token = people_token(Seal, Digest),
    {[Person, Sealed | Row], Rows} = people_ask(Live, Token, Name, Fields, Joins, Params),
    gate_require(Person =/= nil),
    gate_require(people_token_open(Seal, crypto:hash(sha256, Token), Person, Sealed) =:= Digest),
    {(people_somebody(Seal, Person, Row))#{sealed => Sealed, token => Token}, Rows}.

people_ask({postgres, Pool, {Schema, Seal}}, Token, Name, Fields, Joins, Params) ->
    #{rows := [First | _] = Rows} = people_query(Pool, Name, <<
        "SELECT ", (pg_contract_fields())/binary,
        ", pg_catalog.current_setting('statement_timeout'), grant_epoch, grant_digest, people, t.person, t.sealed, who.mark, who.sealed",
        Fields/binary, (people_from(Schema))/binary, Joins/binary
    >>, [Token | Params]),
    {_, Role} = aiv_storage(),
    {Role, [Timeout, Epoch, Active, <<"rows">> | Asks]} =
        pg_check_binding(Seal, <<"read committed">>, First),
    Timeout = <<(integer_to_binary(?PEOPLE_LIMIT))/binary, "ms">>,
    Policy = gate_digest(),
    case Active of
        <<>> -> throw(aiv_denied);
        Policy when Epoch > 0 -> ok;
        _ -> throw(aiv_stale_directory)
    end,
    {lists:sublist(Asks, 4), [lists:nthtail(14, Row) || Row <- Rows]}.

%% The records with these names, as far as they are there, in one statement: the value, the role
%% of this person and what a change needs.
people_load(_, _, Wanted) when length(Wanted) > ?PEOPLE_GIVEN -> throw({aiv_many, length(Wanted)});
people_load({postgres, _, {Schema, Seal}} = Live, Digest, Wanted) ->
    Names = #{people_entity(Seal, kind(Kind), Key) => {Kind, Key} || {Kind, Key} <- Wanted},
    {Self, Rows} = people_select(Live, Digest, <<"aiv_people_load">>, <<", " ?PEOPLE_WHOLE>>,
        <<" LEFT JOIN LATERAL pg_catalog.unnest($2::bytea[]) AS m(entity) ON true", (people_whole(Schema))/binary>>,
        [maps:keys(Names)]),
    Records = people_opened(Seal, Self, [{kind(element(1, maps:get(Entity, Names))), Row} || [Entity | _] = Row <- Rows, Entity =/= nil]),
    {Self, #{maps:get(Entity, Names) => Record || #{entity := Entity} = Record <- Records}}.

%% The rows of one statement as records. Many of them lie in the same one, and each record above
%% is opened once.
people_opened(Seal, Self, Rows) ->
    {Records, _} = lists:mapfoldl(fun({K, Row}, Known) -> people_record(Seal, Self, K, Row, Known) end, #{}, Rows),
    lists:append(Records).

%% A row as a record of this kind. One whose seal does not open is not there.
people_record(Seal, Self, #{name := Kind, tag := Tag, reads := Most} = K,
              [Entity, Number, Parent, Above, Shown, Sealed, Lines, Upper, Role, Of, Place, Grant | Frame], Known) ->
    Number = people_number(Seal, Tag),
    case people_line(Seal, [Entity, Number, Parent, Above, Shown, Sealed]) of
        {<<Whole/binary>>, Names} ->
            [Tag, Key] = binary:split(Whole, <<0>>),
            {Version, Value, Made} = people_value(Seal, K, Key, Frame),
            {Own, Given} = people_right(Seal, Self, Entity, Above, [Upper, Role, Of, Place, Grant]),
            %% Only somebody without a role depends on what everybody may see.
            {Clear, Now} = case Own =:= denied andalso Most =:= public of
                true -> people_clear(Seal, Above, Names, Lines, Known);
                false -> {false, Known}
            end,
            {[#{kind => Kind, key => Key, entity => Entity, above => Above, names => Names, version => Version, shown => Shown,
                value => Value, made => Made, clear => Clear, role => Own, grant => Given}], Now};
        invalid -> {[], Known}
    end.

%% Whether everybody may see each record above. The row of each says it, and a row that somebody
%% has changed does not open. The names come from the row below, which is open already.
people_clear(_, [], [], _, Known) -> {true, Known};
people_clear(Seal, Above, Names, Lines, Known) when is_list(Lines), length(Lines) =:= length(Above) ->
    lists:foldl(fun({{At, Entity}, Whole, Line}, {Clear, Now}) ->
        Good = case Now of
            #{{Entity, Line} := Before} -> Before;
            _ ->
                <<Shown, Sealed/binary>> = Line,
                Around = lists:sublist(Above, At - 1),
                Row = [Entity, people_kind_of(Seal, Whole), people_parent(Around), Around, Shown =:= 1, Sealed],
                Shown =:= 1 andalso people_line(Seal, Row) =:= {Whole, lists:sublist(Names, At - 1)}
        end,
        {Clear andalso Good, Now#{{Entity, Line} => Good}}
    end, {true, Known}, lists:zip3(lists:enumerate(Above), Names, Lines));
people_clear(_, _, _, _, Known) -> {false, Known}.

%% A row whose seal does not open gives no right, and neither does one of another record.
people_right(_, nobody, _, _, _) -> {denied, none};
people_right(_, _, _, _, [nil | _]) -> {denied, none};
%% The role can be one on a record above. Then the kind and the place are those of that record.
people_right(Seal, #{person := Person}, Entity, Above, [Upper, Number, Of, Place, Sealed]) ->
    Here = Upper =:= Entity,
    case (Here orelse lists:member(Upper, Above)) andalso people_role_open(Seal, [Upper, Person, Number, Of, Place], Sealed) of
        <<Whole/binary>> ->
            case seal_index(Seal, <<"entity">>, Whole) of
                Upper when Here -> {people_role(Number), {Upper, Sealed}};
                Upper -> {people_role(min(Number, 2)), {Upper, Sealed}};
                _ -> {denied, none}
            end;
        _ -> {denied, none}
    end.

people_value(_, _, _, [nil, nil, nil, nil]) -> {0, #{}, none};
people_value(Seal, #{tag := Tag, shape := {record, _, _, Fields}}, Key, Frame) ->
    {#{<<"kind">> := Tag, <<"key">> := Key, <<"version">> := V, <<"value">> := Value, <<"made">> := Made}, _} =
        pg_auth_frame(Seal, Frame),
    %% A field that can be missing came after this version.
    Later = #{Field => null || {Field, {nullable, _}} <- Fields},
    {V + 1, maps:merge(Later, Value), Made}.

%% Whether this person gets the record at all. Whoever reads no field of it does not, and is
%% never told that it is there. Without a role that is for whatever everybody may see.
people_reads(#{version := 0}) -> false;
people_reads(#{kind := Kind, role := denied, clear := Clear, value := Value}) ->
    #{reads := Most} = K = kind(Kind),
    Most =:= public andalso Clear andalso people_shown(K, Value);
people_reads(#{kind := Kind, role := Role}) ->
    #{reads := Most} = kind(Kind),
    people_height(Role) >= people_height(Most).

%% What a record has to say before everybody may see it.
people_shown(#{says := When}, Value) -> maps:with(maps:keys(When), Value) =:= When.

people_writes(#{kind := Kind, role := Role}) -> people_height(Role) >= maps:get(least, kind(Kind)).

%% The fields that this role reads. A JSON client and a page get no other one.
people_fields(Kind, Role, Value) ->
    #{roles := Roles} = kind(Kind),
    maps:filter(fun(Field, _) -> people_field(Role, maps:get(Field, Roles)) end, Value).

%% The fields that somebody with this role does not read. They change none of them, and hear no
%% more about a guess than that it is refused.
people_hidden(#{roles := Roles}, Role) -> [Field || Field := Least <- Roles, not people_field(Role, Least)].

people_field(owner, _) -> true;
people_field(_, public) -> true;
people_field(denied, _) -> false;
people_field(_, member) -> true;
people_field(Role, Least) -> Role =:= Least.

%% For a page: what the person reads, and for the host alone the role and the whole value, on
%% which the forms of the page depend.
people_raw(#{kind := Kind, key := Key, version := Version, value := Value, role := Role}) ->
    #{<<"key">> => Key, <<"version">> => Version, <<"value">> => people_fields(Kind, Role, Value),
      <<"role">> => Role, <<"open">> => true, <<"whole">> => Value}.

people_get(Found, Name) ->
    case Found of
        #{Name := Record} -> gate_require(people_reads(Record)), Record;
        _ -> throw(aiv_denied)
    end.

%% `held` is for a question about the record, which only people with a role ask.
people_apply({What, Kind, Key}, _, Digest, Live) when What =:= read; What =:= held ->
    {_, Found} = people_load(Live, Digest, [{Kind, Key}]),
    #{version := Version, value := Value, role := Role} = people_get(Found, {Kind, Key}),
    gate_require(What =:= read orelse Role =/= denied),
    {#{<<"key">> => Key, <<"version">> => Version, <<"value">> => people_fields(Kind, Role, Value)}, read};
%% Several records for a view, each only if this person gets it.
people_apply({get, Kind, Keys}, _, Digest, Live) ->
    {_, Found} = people_load(Live, Digest, [{Kind, Key} || Key <- Keys]),
    {[people_raw(Record) || Key <- Keys, #{{Kind, Key} := Record} <- [Found], people_reads(Record)], read};
%% The one with this name. PostgreSQL finds it by a digest, and the value that opens says whether
%% it is the right one.
people_apply({named, Kind, Place, Text}, _, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    #{key := Field, within := Within} = K = kind(Kind),
    Parent = case {Within, Place} of
        {none, none} -> <<>>;
        {{_, Above}, {ok, Key}} -> people_entity(Seal, kind(Above), Key);
        _ -> throw(aiv_invalid)
    end,
    {Self, Rows} = people_select(Live, Digest, <<"aiv_people_named">>, <<", " ?PEOPLE_WHOLE>>,
        <<" LEFT JOIN LATERAL (SELECT r.entity_key AS entity FROM ", Schema/binary, ".records AS r "
          "WHERE r.name=$2 AND pg_catalog.octet_length(r.name)=32) AS m ON true", (people_whole(Schema))/binary>>,
        [case Text of <<>> -> <<0:256>>; _ -> people_labelled(Seal, K, Parent, Text) end]),
    Records = [Record || Record <- people_opened(Seal, Self, [{K, Row} || [Entity | _] = Row <- Rows, Entity =/= nil]),
                         people_reads(Record), maps:get(Field, maps:get(value, Record), none) =:= Text,
                         people_parent(maps:get(above, Record)) =:= Parent],
    {[people_raw(Record) || Record <- Records], read};
people_apply({What, Kind, Place, After, Limit}, _, Digest, Live) when What =:= list; What =:= mine; What =:= public ->
    {Records, Next} = people_page(What, kind(Kind), Place, After, Limit, Digest, Live),
    {#{<<"items">> => [people_raw(Record) || Record <- Records], <<"next">> => Next}, read};
people_apply({keys, What, Kind, Place, After, Limit}, _, Digest, Live) ->
    {Records, Next} = people_page(What, kind(Kind), Place, After, Limit, Digest, Live),
    Items = [#{<<"key">> => Key, <<"version">> => Version} || #{key := Key, version := Version} <- Records],
    {#{<<"items">> => Items, <<"next">> => Next}, read};
%% Everybody whom the service knows may create a record of their own, in a record that they see.
%% Whoever creates one in a record without owning it writes there. How many is no right.
people_apply({may, {create, Kind, none}}, _, Digest, Live) ->
    gate_require(maps:get(owned, kind(Kind)) > 0),
    _ = people_select(Live, Digest, <<"aiv_people_who">>, <<>>, <<>>, []),
    {#{}, read};
people_apply({may, {create, Kind, Key}}, _, Digest, Live) ->
    #{within := {_, Above}} = K = kind(Kind),
    {_, Found} = people_load(Live, Digest, [{Above, Key}]),
    _ = people_under(K, people_get(Found, {Above, Key})),
    {#{}, read};
people_apply({create, Kind, Id, Given}, Ns, Digest, Live) ->
    people_create(kind(Kind), Id, Given, Ns, Digest, Live, ?PEOPLE_TRIES);
people_apply({change, Kind, Key, Id, V, Fields}, Ns, Digest, Live) ->
    people_changes(kind(Kind), Key, Id, V, {change, Fields}, Ns, Digest, Live, ?PEOPLE_TRIES);
people_apply({write, Kind, Key, Id, V, Value}, Ns, Digest, Live) ->
    people_changes(kind(Kind), Key, Id, V, {write, Value}, Ns, Digest, Live, ?PEOPLE_TRIES);
people_apply({operation, Kind, Name, Key, Id, V, Input}, Ns, Digest, Live) ->
    people_changes(kind(Kind), Key, Id, V, {operation, Name, Input}, Ns, Digest, Live, ?PEOPLE_TRIES);
people_apply({people, Kind, Key, After, Limit}, _, Digest, {postgres, _, {Schema, Seal}} = Live) ->
    {_, Found} = people_load(Live, Digest, [{Kind, Key}]),
    #{role := Role, entity := Entity, above := Above} = people_role_on(Found, {Kind, Key}),
    #{tag := Tag} = K = kind(Kind),
    gate_require(people_shares(K, Role)),
    Place = [people_number(Seal, Tag), people_parent(Above)],
    {Known, From} = people_after(Seal, [<<"people">>, Entity], After, <<0:128>>),
    {_, Rows} = people_select(Live, Digest, <<"aiv_people_of">>, <<", m.person, m.role, m.sealed, w.mark, w.sealed">>,
        <<" LEFT JOIN LATERAL (SELECT person, role, sealed, ", ?PEOPLE_HOLDER, " FROM ", Schema/binary, ".grants "
          "WHERE entity_key=$2 AND person>$3 ORDER BY person LIMIT $4) AS m ON true",
          (people_row_of(Schema, <<"m">>, <<"w">>))/binary, " ORDER BY m.person">>,
        [Entity, From, Limit + 1]),
    people_position_known(Known),
    {Page, Next} = people_page(Rows, Limit, fun([Person | _]) -> people_position(Seal, [<<"people">>, Entity], Person) end),
    Items = lists:append([case {people_role_open(Seal, [Entity, Person, Own | Place], Row), people_who(Seal, Person, Held)} of
        {<<_/binary>>, #{name := Name}} -> [#{<<"person">> => Name, <<"role">> => atom_to_binary(people_role(Own))}];
        _ -> []
    end || [Person, Own, Row | Held] <- Page]),
    {#{<<"items">> => Items, <<"next">> => Next}, read};
people_apply({share, Kind, Key, Name, Given}, _, Digest, Live) ->
    people_share(kind(Kind), Key, Name, Given, Digest, Live, ?PEOPLE_TRIES);
people_apply(_, _, _, _) -> throw(aiv_invalid).

%% A name that nobody has yet gets the role like any other one, and whoever shares hears nothing
%% about it. So the row of somebody new goes along, and the function puts it in only with a role.
people_share(#{name := Kind, tag := Tag, reads := Most} = K, Key, Name, Given, Digest, {postgres, _, {_, Seal}} = Live, Tries) ->
    {#{person := Self} = Asks, Found} = people_load(Live, Digest, [{Kind, Key}]),
    #{entity := Entity, above := Above, grant := {Upper, Grant}} = people_role_on(Found, {Kind, Key}),
    Role = case Given of
        <<"none">> -> 0;
        <<"member">> -> 1;
        <<"editor">> -> 2;
        _ -> throw(aiv_invalid)
    end,
    %% A role with which the person reads nothing would only be a gap in their list.
    gate_require(Role =:= 0 orelse Role >= people_height(Most)),
    {Person, Row} = people_called(Live, Name),
    Whole = people_name(K, Key),
    %% The function checks the rule. Its refusal tells nothing about the person.
    case people_call(Live, Asks, K, <<"share">>, [Entity, Upper, Grant, Person, Role,
             people_role_seal(Seal, [Entity, Person, Role, people_number(Seal, Tag), people_parent(Above)], Whole)
             | people_change(Seal, Whole, Entity, Self, Person, Role)] ++ Row) of
        1 -> {#{<<"key">> => Key, <<"person">> => Name, <<"role">> => Given}, commit};
        0 -> throw(aiv_denied);
        %% Somebody else has just brought the same name.
        2 when Tries > 1 -> people_share(K, Key, Name, Given, Digest, Live, Tries - 1);
        2 -> throw(aiv_changed)
    end.

%% The record for somebody with a role in it, also before it has a value.
people_role_on(Found, Name) ->
    case Found of
        #{Name := #{role := Role} = Record} when Role =/= denied -> Record;
        _ -> throw(aiv_denied)
    end.

%% A page of a list. `list` has the records on which this person has a role: in a record above,
%% or without one those with a role of their own. `mine` has those that they own, and `public`
%% those that everybody may see.
people_page(What, #{list := true, newest := Newest, within := Within} = K, Place, After, Limit, Digest,
            {postgres, _, {Schema, Seal}} = Live) ->
    Number = people_number(Seal, maps:get(tag, K)),
    Parent = case {What, Within, Place} of
        {mine, _, none} -> none;
        {_, none, none} -> <<>>;
        {_, {_, Above}, {ok, Key}} -> people_entity(Seal, kind(Above), Key);
        _ -> throw(aiv_invalid)
    end,
    Bound = [<<"list">>, atom_to_binary(What), <<Number:64>>, case Parent of none -> <<>>; _ -> Parent end],
    First = case Newest of true -> 9223372036854775807; false -> 0 end,
    {Known, <<Mode, From:64>>} = people_after(Seal, Bound, After, <<0, First:64>>),
    Walk = fun(Table, Start, Again) -> people_walk_sql(Schema, Table, Start, Again, Newest) end,
    %% What a person has a role on by itself, in this one record above if there is one. Each of
    %% these walks has an index of its own, so it passes no row that the list does not have.
    There = <<" AND g.parent=$3">>,
    Mine = fun(More) ->
        Walk(<<"grants">>, <<"g.person=t.person AND g.kind=$2", More/binary>>, <<"g.person=w.person AND g.kind=$2", More/binary>>)
    end,
    {Name, Source} = case What of
        public ->
            In = <<"g.kind=$2 AND g.parent=$3 AND g.shown">>,
            {<<"aiv_people_public">>, <<"SELECT 0 AS mode, v.* FROM (", (Walk(<<"records">>, <<In/binary, " AND h.has">>, In))/binary, ") AS v">>};
        mine -> {<<"aiv_people_mine">>, <<"SELECT 0 AS mode, v.* FROM (", (Mine(<<" AND g.role=3 AND $3::bytea IS NOT NULL">>))/binary, ") AS v">>};
        list when Parent =:= <<>> ->
            {<<"aiv_people_list">>, <<"SELECT 0 AS mode, v.* FROM (", (Mine(There))/binary, ") AS v">>};
        list ->
            In = <<"g.kind=$2 AND g.parent=$3">>,
            {<<"aiv_people_within">>, <<
                "SELECT 1 AS mode, v.* FROM (", (Walk(<<"records">>, <<In/binary, " AND h.has">>, In))/binary, ") AS v "
                "UNION ALL SELECT 2, v.* FROM (", (Walk(<<"grants">>, <<"g.person=t.person AND NOT h.has AND g.kind=$2", There/binary>>,
                                                       <<"g.person=w.person AND g.kind=$2", There/binary>>))/binary, ") AS v">>}
    end,
    %% Whether the person has a role above with which they read these records, and whether
    %% everybody may see the records above. Without that the list has nothing, and says nothing
    %% about how much there is.
    {Has, Least} = case Name of
        <<"aiv_people_within">> ->
            {<<" LEFT JOIN LATERAL (SELECT EXISTS (SELECT FROM ", Schema/binary, ".records AS a "
               "CROSS JOIN LATERAL pg_catalog.unnest(a.above || a.entity_key) AS e(entity) "
               "CROSS JOIN LATERAL (SELECT role FROM ", Schema/binary, ".grants WHERE entity_key=e.entity AND person=t.person LIMIT 1) AS o "
               "WHERE a.entity_key=$3 AND least(o.role, 2) >= $6::integer) AS has) AS h ON true">>, [max(1, people_height(maps:get(reads, K)))]};
        <<"aiv_people_public">> ->
            {<<" LEFT JOIN LATERAL (SELECT NOT EXISTS (SELECT FROM ", Schema/binary, ".records AS p JOIN ", Schema/binary,
               ".records AS a ON a.entity_key=ANY(p.above || p.entity_key) WHERE p.entity_key=$3 AND NOT a.shown) AS has) AS h ON true">>, []};
        _ -> {<<>>, []}
    end,
    {Self, Rows} = people_select(Live, Digest, <<Name/binary, (case Newest of true -> <<"_new">>; false -> <<>> end)/binary>>,
        <<", m.mode, m.ord, " ?PEOPLE_WHOLE>>,
        <<Has/binary, " LEFT JOIN LATERAL (", Source/binary, ") AS m ON true", (people_whole(Schema))/binary,
          " ORDER BY m.ord", (case Newest of true -> <<" DESC">>; false -> <<>> end)/binary>>,
        [Number, case Parent of none -> <<>>; _ -> Parent end, From, Limit + 1 | Least]),
    people_position_known(Known),
    %% The role above came or went between two pages, and the places of one list mean nothing in
    %% the other one.
    case Rows of
        [[Now | _] | _] when Mode =/= 0, Now =/= nil, Now =/= Mode -> throw(aiv_position);
        _ -> ok
    end,
    {Page, Next} = people_page(Rows, Limit, fun([Own, Seq | _]) -> people_position(Seal, Bound, <<Own, Seq:64>>) end),
    Opened = people_opened(Seal, Self, [{K, lists:nthtail(2, Row)} || [_, _, Entity | _] = Row <- Page, Entity =/= nil]),
    %% PostgreSQL chose the rows by columns that the host opens only now. A list of a person has
    %% nothing on which they have no role, also if everybody may see it.
    Records = [Record || #{role := Role} = Record <- Opened, people_reads(Record),
                         case What of public -> true; mine -> Role =:= owner; list -> Role =/= denied end],
    {Records, Next};
people_page(_, _, _, _, _, _, _) -> throw(aiv_invalid).

%% Whether this person may create a record of this kind in that one. Whoever owns their own only
%% has to see it.
people_under(#{owned := Most}, Above) when Most > 0 -> Above;
people_under(#{least := Least}, #{role := Role} = Above) ->
    gate_require(min(people_height(Role), 2) >= Least),
    Above.

%% A repetition is the same request with the same content.
people_again(#{<<"asked">> := Before}, [_, Part], Ask) -> gate_again(Before =:= seal_asked(Part, Ask)).

%% A person in one record, and no name. In another record the same person is another one. Two
%% kinds can have a record with the same key, so the kind counts too.
people_ref(Seal, Ns, #{name := Kind}, Key, #{refers := Refers}) -> gate_ref(Seal, Ns, [Kind, Key], Refers).

%% Change one record: look at it, find out what it becomes, and store that if everything that
%% it rests on is still as it was. No lock waits for code of the program. If something has
%% changed in between, all of it happens again.
people_changes(#{name := Kind, operated := Operated} = K, Key, Id, V, Ask, Ns, Digest, {postgres, _, {_, Seal}} = Live, Tries) ->
    case Ask of
        {operation, Name, _} -> kind_ask(Kind, Name) =/= none orelse throw(aiv_invalid);
        %% The owner of a record that an operator has started stores its first value.
        {write, _} when V =:= 0 -> ok;
        _ -> Operated andalso throw(aiv_invalid)
    end,
    Input = case Ask of {operation, _, Sent} -> Sent; _ -> none end,
    {Self, Found} = people_load(Live, Digest, lists:usort([{Kind, Key} | people_named(Ask, Kind)])),
    #{version := Now, value := Old, role := Role, made := Made, entity := Entity, grant := {Upper, Grant}} = Record =
        people_role_on(Found, {Kind, Key}),
    gate_require(people_writes(Record)),
    Request = gate_named(Seal, [<<"change">>, people_name(K, Key), maps:get(refers, Self), <<V:64>>, Id]),
    Command = #{<<"id">> => Id, <<"key">> => Key, <<"version">> => V},
    case V =:= Now of
        %% Somebody else has changed it, or this request has.
        false ->
            {Then, Texts} = people_revision(Live, Entity, V + 1),
            gate_fresh(maps:get(<<"id">>, Then, none) =:= Request),
            people_again(Then, Texts, Ask),
            {receipt(Command), replay};
        true ->
            Actor = people_ref(Seal, Ns, K, Key, Self),
            Time = erlang:system_time(second),
            First = [Author, Created] = case Made of none -> [Actor, Time]; _ -> Made end,
            {Next, Given} = case Ask of
                {write, Value} when is_map(Value) ->
                    %% Whoever does not read a field sends the value without it.
                    Hidden = people_hidden(K, Role),
                    gate_require(map_size(maps:with(Hidden, Value)) =:= 0),
                    {maps:merge(maps:with(Hidden, Old), Value), #{}};
                {change, Fields} ->
                    gate_require(map_size(maps:with(people_hidden(K, Role), Fields)) =:= 0),
                    {maps:merge(Old, Fields), #{}};
                {operation, Run, _} ->
                    Ctx = #{<<"role">> => people_word(Role), <<"actor">> => Actor, <<"author">> => Author,
                            <<"now">> => Time, <<"created">> => Created, <<"key">> => Key},
                    people_run(K, Run, Ctx, Input, Old, Found, Digest, Live)
            end,
            ok = people_vote(K, Command#{<<"value">> => Next}, Old),
            ok = people_stays(K, V, Old, Next),
            ok = people_refers(K, Old, Next, maps:merge(Found, Given), Digest, Live),
            Bound = Command#{<<"id">> := Request, <<"value">> => Next, <<"actor">> => Actor, <<"kind">> => maps:get(tag, K),
                             <<"made">> => First, <<"asked">> => Ask},
            [Index, Entity, Revision, Frame] = seal_frame(Seal, 0, Bound),
            {Rest, Seen} = people_rests(maps:remove({Kind, Key}, Given)),
            #{above := Above, names := Names, shown := Before} = Record,
            {Parent, Shown} = {people_parent(Above), people_shown(K, Next)},
            Label = people_label(Seal, K, Parent, Next),
            %% The seal of the place covers what everybody may see. Most changes leave that alone.
            Line = case Shown of
                Before -> <<>>;
                _ -> people_line_seal(Seal, Entity, people_number(Seal, maps:get(tag, K)), Parent, Above, Shown, people_name(K, Key), Names)
            end,
            case people_call(Live, Self, K, <<"write">>, [Entity, Upper, Grant, Index, Revision, Frame, Shown, Line, Label, Rest, Seen]) of
                1 -> {receipt(Command), commit};
                3 -> people_taken(Live, K, Label);
                0 -> throw(aiv_denied);
                2 when Tries > 1 -> people_changes(K, Key, Id, V, Ask, Ns, Digest, Live, Tries - 1);
                %% Nothing is written, and that is known.
                2 -> throw(aiv_changed)
            end
    end.

%% A record never leaves the one in which it lies.
people_stays(#{within := none}, _, _, _) -> ok;
people_stays(#{within := {Field, _}}, V, Old, Next) ->
    true = V > 0,
    gate_require(maps:get(Field, Next) =:= maps:get(Field, Old)).

%% Every key that a new value names for the first time. The record is there, and this person
%% gets it. A missing one and one that is not for them are the same refusal.
people_refers(#{shape := Shape}, Old, Next, Found, Digest, Live) ->
    Before = case map_size(Old) of 0 -> []; _ -> kind_keys(Shape, Old) end,
    New = lists:usort(kind_keys(Shape, Next)) -- Before,
    _ = people_all(New, Found, Digest, Live),
    ok.

%% These records, from what was read before and from one more statement.
people_all(Names, Found, Digest, Live) ->
    All = case [Name || Name <- lists:usort(Names), not is_map_key(Name, Found)] of
        [] -> Found;
        Missing -> {_, More} = people_load(Live, Digest, Missing), maps:merge(Found, More)
    end,
    [people_get(All, Name) || Name <- Names],
    All.

%% The records that a request names, which the host has to look at in any case.
people_named({operation, Name, Input}, Kind) -> people_sent(Kind, Name, Input);
people_named({input, Input}, Kind) -> people_sent(Kind, <<"create">>, Input);
people_named({value, Value}, Kind) ->
    #{shape := Shape} = kind(Kind),
    kind_keys(Shape, Value);
people_named(_, _) -> [].

people_sent(Kind, Name, Input) ->
    case kind_ask(Kind, Name) of
        {none, _, _} when Input =:= none -> [];
        {Shape, _, _} when Shape =/= none, is_map(Input) -> kind_keys(Shape, Input);
        _ -> throw(aiv_invalid)
    end.

%% The keys in a value, each with its kind. A value of another shape has none here, and the
%% decoder refuses it later.
kind_keys({key, Kind}, Key) when is_binary(Key) ->
    try match = web_key(Key), [{Kind, Key}] catch error:_ -> throw(aiv_invalid) end;
kind_keys({nullable, Shape}, Value) when Value =/= null -> kind_keys(Shape, Value);
kind_keys({list, Shape}, Values) when is_list(Values) -> lists:append([kind_keys(Shape, Value) || Value <- Values]);
kind_keys({record, _, _, Fields}, Value) when is_map(Value) ->
    lists:append([kind_keys(Shape, One) || {Name, Shape} <- Fields, #{Name := One} <- [Value]]);
kind_keys(_, _) -> [].

%% Run an operation of the program with the records that it asks for. The host gives a record
%% only if this person gets it.
people_run(#{name := Kind, shape := Shape}, Name, Ctx, Input, Old, Found, Digest, Live) ->
    {Sent, Loads, _} = kind_ask(Kind, Name),
    Values = [{Sent, Input} || Sent =/= none] ++ [{Shape, Old} || Old =/= none],
    {Loaded, Given} = people_given(Loads, #{input => Input, old => Old}, Values, [], #{}, Found, Digest, Live),
    Result = people_alone(fun() ->
        Before = case Old of none -> none; _ -> decode_record(Shape, Old) end,
        case kind_run(Kind, Name, Ctx, Input, Before, [people_decoded(One) || One <- Loaded]) of
            {ok, Next} -> {ok, web_encode(Shape, Next)};
            {error, Why} -> {error, Why}
        end
    end),
    case Result of
        {ok, Next} -> {Next, Given};
        {error, nil} -> throw(aiv_rejected);
        {error, Why} when is_binary(Why) -> throw({aiv_rejected, Why});
        invalid -> throw(aiv_invalid);
        failed -> error(operation_failed)
    end.

%% Whether an operation takes these values now, for a button that has all of them. The answer is
%% the one of the operation itself. Without everything that it asks for there is none: another
%% record, who asks and who made the record, and when. Then the button stays, and so it does if
%% the operation fails.
people_suits(Kind, Name, Input, #{role := Role, whole := Value, key := Key}) ->
    {_, Loads, Asks} = kind_ask(Kind, Name),
    Loads =/= [] orelse Asks -- [<<"actor">>, <<"author">>, <<"created">>] =/= Asks orelse begin
        Ctx = #{<<"role">> => people_word(Role), <<"now">> => erlang:system_time(second), <<"key">> => Key},
        false =/= people_alone(fun() ->
            case kind_run(Kind, Name, Ctx, Input, decode_record(maps:get(shape, kind(Kind)), Value), []) of {ok, _} -> true; _ -> false end
        end)
    end.

people_decoded({one, #{kind := Kind, value := Value}}) -> decode_record(maps:get(shape, kind(Kind)), Value);
people_decoded({all, Kind, Records}) ->
    Shape = maps:get(shape, kind(Kind)),
    #{{key, Key} => {ok, decode_record(Shape, Value)} || #{key := Key, value := Value} <- Records}.

%% One statement for everything that is known by name now, and then the next step.
people_given([], _, _, Loaded, Given, _, _, _) -> {Loaded, Given};
people_given(Loads, Places, Values, Loaded, Given, Found, Digest, Live) ->
    {Now, Later} = people_ready(Loads, length(Loaded)),
    Wanted = [case Load of
        {one, Kind, Place, Field} ->
            From = case Place of At when is_integer(At) -> {one, #{value := Own}} = lists:nth(At, Loaded), Own; _ -> maps:get(Place, Places) end,
            case From of #{Field := Key} when is_binary(Key) -> {Load, [{Kind, Key}]}; _ -> throw(aiv_invalid) end;
        {all, Kind} -> {Load, [Name || {Own, _} = Name <- lists:usort(lists:append([kind_keys(Shape, Value) || {Shape, Value} <- Values])), Own =:= Kind]}
    end || Load <- Now],
    %% A Dict that comes later gets at least what is named by now, so one statement has that too.
    Ahead = [Name || {all, Kind} <- Later, {Own, _} = Name <- lists:append([kind_keys(Shape, Value) || {Shape, Value} <- Values]), Own =:= Kind],
    All = people_all(lists:append([Names || {_, Names} <- Wanted]) ++ Ahead, Found, Digest, Live),
    New = [case Load of
        {one, _, _, _} -> {one, maps:get(hd(Names), All)};
        {all, Kind} -> {all, Kind, [maps:get(Name, All) || Name <- Names]}
    end || {Load, Names} <- Wanted],
    Records = lists:append([case One of {one, Record} -> [Record]; {all, _, Many} -> Many end || One <- New]),
    Next = maps:merge(Given, #{{Kind, Key} => Record || #{kind := Kind, key := Key} = Record <- Records}),
    map_size(Next) =< ?PEOPLE_GIVEN orelse throw({aiv_many, map_size(Next)}),
    More = [{maps:get(shape, kind(Kind)), Value} || #{kind := Kind, value := Value} <- Records],
    people_given(Later, Places, Values ++ More, Loaded ++ New, Next, All, Digest, Live).

%% The next loads that need none of the others. A Dict has what stands anywhere before it.
people_ready([First | Rest], Done) ->
    Ready = fun({one, _, Place, _}) -> not is_integer(Place) orelse Place =< Done; (_) -> false end,
    {More, Later} = case First of {all, _} -> {[], Rest}; _ -> lists:splitwith(Ready, Rest) end,
    {[First | More], Later}.

%% What the change rests on: the records that the operation was given, each as it was read.
people_rests(Given) ->
    lists:unzip([{Entity, Version} || #{entity := Entity, version := Version} <- maps:values(Given)]).

people_word(owner) -> <<"Owner">>;
people_word(editor) -> <<"Editor">>;
people_word(member) -> <<"Member">>.

people_vote(#{name := Kind, shape := Shape}, Command, Previous) ->
    gate_voted(vote(Command, Previous, fun(Input) ->
        typed_invoke(Input, Shape, fun(Key, Next, Prior) -> kind_vote(Kind, Key, Next, Prior) end)
    end)).

%% The program works alone, with the limits of a rule.
people_alone(Fun) ->
    {Pid, Ref} = spawn_opt(fun() ->
        exit({done, try Fun() catch throw:bad_record -> invalid; _:_ -> failed end})
    end, [monitor, {max_heap_size, #{size => 4000000, kill => true, error_logger => false}}]),
    receive
        {'DOWN', Ref, process, Pid, {done, Result}} -> Result;
        {'DOWN', Ref, process, Pid, _} -> failed
    after 1000 ->
        exit(Pid, kill),
        receive {'DOWN', Ref, process, Pid, _} -> failed end
    end.

%% A new record: of a person, or in a record where the person writes. An accepted request keeps
%% its receipt, also when the same one would be refused now.
people_create(#{owned := 0, within := none}, _, _, _, _, _, _) -> throw(aiv_denied);
people_create(#{name := Kind, created := Built} = K, Id, Ask, Ns, Digest, {postgres, _, {_, Seal}} = Live, Tries) ->
    Built =:= (element(1, Ask) =:= input) orelse throw(aiv_invalid),
    {#{refers := Refers} = Self, Found} = people_load(Live, Digest, lists:usort(people_named(Ask, Kind))),
    Request = gate_named(Seal, [<<"create">>, maps:get(tag, K), Refers, Id]),
    Again = fun(Refusal) ->
        case people_receipt(Live, Request) of
            {#{<<"key">> := Key} = Then, Texts} ->
                people_again(Then, Texts, Ask),
                {receipt(#{<<"id">> => Id, <<"key">> => Key, <<"version">> => 0}), replay};
            _ -> throw(Refusal)
        end
    end,
    try people_made(K, Id, Ask, Ns, Self, Found, Request, Digest, Live) of
        {1, Command} -> {receipt(Command), commit};
        {2, _} when Tries > 1 -> people_create(K, Id, Ask, Ns, Digest, Live, Tries - 1);
        {2, _} -> throw(aiv_changed);
        {3, Label} -> Again(try people_taken(Live, K, Label) catch throw:Taken -> Taken end);
        {4, _} -> Again({aiv_rejected, <<"full">>});
        {0, _} -> Again(aiv_denied)
    catch throw:Refusal -> Again(Refusal) end.

people_made(#{tag := Tag, within := Within, owned := Most} = K, Id, Ask, Ns, #{refers := Refers, person := Person} = Self,
            Found, Request, Digest, {postgres, _, {_, Seal}} = Live) ->
    <<Made:16/binary, _/binary>> = seal_index(Seal, <<"made">>, [Tag, Refers, Id]),
    Key = binary:encode_hex(Made, lowercase),
    Actor = people_ref(Seal, Ns, K, Key, Self),
    Time = erlang:system_time(second),
    {Value, Given} = case Ask of
        {value, Own} -> {Own, #{}};
        {input, Input} ->
            Role = case Most of 0 -> <<"Editor">>; _ -> <<"Owner">> end,
            Ctx = #{<<"role">> => Role, <<"actor">> => Actor, <<"author">> => Actor,
                    <<"now">> => Time, <<"created">> => Time, <<"key">> => Key},
            people_run(K, <<"create">>, Ctx, Input, none, Found, Digest, Live)
    end,
    Command = #{<<"id">> => Id, <<"key">> => Key, <<"version">> => 0},
    ok = people_vote(K, Command#{<<"value">> => Value}, #{}),
    All = people_all(kind_keys(maps:get(shape, K), Value), maps:merge(Found, Given), Digest, Live),
    {Parent, Above, Names, {Upper, Grant}} = case Within of
        none -> {<<>>, [], [], {<<>>, <<>>}};
        {In, Kind} ->
            #{entity := Outer, above := Line, names := Whole, grant := Right} = Around =
                people_under(K, maps:get({Kind, maps:get(In, Value)}, All)),
            {Outer, Line ++ [Outer], Whole ++ [people_name(kind(Kind), maps:get(key, Around))],
             case Most of 0 -> Right; _ -> {<<>>, <<>>} end}
    end,
    Bound = Command#{<<"id">> := Request, <<"value">> => Value, <<"actor">> => Actor, <<"kind">> => Tag,
                     <<"made">> => [Actor, Time], <<"asked">> => Ask},
    [Index, Entity, 1, Frame] = seal_frame(Seal, 0, Bound),
    Number = people_number(Seal, Tag),
    Name = people_name(K, Key),
    {Rest, Seen} = people_rests(Given),
    {Shown, Label} = {people_shown(K, Value), people_label(Seal, K, Parent, Value)},
    Done = people_call(Live, Self, K, <<"create_record">>,
        [Entity, Number, Parent, Above, people_line_seal(Seal, Entity, Number, Parent, Above, Shown, Name, Names),
         Shown, Label, Upper, Grant, Index, Frame, Rest, Seen,
         people_role_seal(Seal, [Entity, Person, 3, Number, Parent], Name)
         | people_change(Seal, Name, Entity, Person, Person, 3)]),
    {Done, case Done of 3 -> Label; _ -> Command end}.

%% PostgreSQL has refused a name because another record has it. That column stands outside every
%% seal, so the value of the other record has to say the same. If it does not, somebody has
%% changed the table: nobody hears that the name is taken, and the operator reads which row it is.
people_taken({postgres, Pool, {Schema, Seal}}, K, Label) ->
    Rows = case Label of
        <<>> -> [];
        _ ->
            #{rows := Others} = people_query(Pool, <<"aiv_people_taken">>, <<
                "SELECT r.entity_key, r.parent, l.* FROM ", Schema/binary, ".records AS r CROSS JOIN LATERAL (SELECT "
                ?AIV_COLUMNS " FROM ", Schema/binary, ".ledger WHERE entity_key=r.entity_key ORDER BY revision DESC LIMIT 1) AS l "
                "WHERE r.name=$1 AND pg_catalog.octet_length(r.name)=32"
            >>, [Label]),
            Others
    end,
    Holds = fun([_, Parent | Frame]) ->
        try {#{<<"value">> := Value}, _} = pg_auth_frame(Seal, Frame), people_label(Seal, K, Parent, Value) =:= Label
        catch _:_ -> false end
    end,
    case [Entity || [Entity | _] = Row <- Rows, not Holds(Row)] of
        [] -> throw({aiv_rejected, <<"taken">>});
        [Entity | _] -> people_damaged(changed_row, <<"records">>, [Entity])
    end.

%% One version of a record, and what a request has left, each with its texts. Without a row there
%% is nothing in it. The caller has looked at the rights.
people_revision(Live, Entity, Revision) ->
    people_stored(Live, <<"aiv_people_revision">>, <<"entity_key=$1 AND revision=$2">>, [Entity, Revision]).

people_receipt({postgres, _, {_, Seal}} = Live, Request) ->
    people_stored(Live, <<"aiv_people_receipt">>, <<"request_id=$1">>, [seal_index(Seal, <<"request">>, Request)]).

people_stored({postgres, Pool, {Schema, Seal}}, Name, Where, Params) ->
    case people_query(Pool, Name, <<"SELECT " ?AIV_COLUMNS " FROM ", Schema/binary, ".ledger WHERE ", Where/binary>>, Params) of
        #{rows := []} -> {#{}, []};
        #{rows := [Row]} -> pg_auth_frame(Seal, Row)
    end.

%% Whether the token belongs to somebody, after a refusal that does not say it.
people_knows(Digest, Db) ->
    try people_select(people_timed(Db), Digest, <<"aiv_people_who">>, <<>>, <<>>, []) of _ -> true
    catch throw:aiv_denied -> false end.

people_shares(#{share := none}, _) -> false;
people_shares(#{share := Least}, Role) -> people_height(Role) >= people_height(Least).

%% A change of a role, and when it was. PostgreSQL stores that time and no other one. It is the one
%% of this computer, in microseconds since 2000, because PostgreSQL keeps a time so.
people_change(Seal, Whole, Entity, Actor, Person, Role) ->
    At = erlang:system_time(microsecond) - 946684800000000,
    [seal_row(Seal, <<"history">>, people_change_bound(<<At:64>>, Entity, Person, Role, Actor), Whole), At].

people_change_bound(At, Entity, Person, Role, Actor) -> [At, Entity, Person, <<Role:64>>, Actor].

%% Every function takes what this service was built for and the exact row of the
%% token that it opened. A row that changed since then stops the call.
people_call({postgres, Pool, {Schema, #{proof := Proof} = Seal}}, #{token := Token, sealed := Sealed},
            #{least := Least, share := Share, owned := Owned} = K, Function, Params) ->
    Rules = iolist_to_binary(lists:join($\s, [integer_to_binary(people_upper(Seal, K)), integer_to_binary(Least),
                                              atom_to_binary(Share), integer_to_binary(Owned)])),
    All = [Proof, gate_digest(), Rules, Token, Sealed | Params],
    Places = lists:join($,, [[$$, integer_to_binary(N)] || N <- lists:seq(1, length(All))]),
    #{rows := [[Done]]} = people_query(Pool, <<"aiv_people_", Function/binary>>, iolist_to_binary(
        [<<"SELECT ">>, Schema, $., Function, $(, Places, $)]), All),
    Done.

people_page([[nil | _]], _, _) -> {[], null};
people_page(Rows, Limit, Position) when length(Rows) > Limit ->
    {Page, [_]} = lists:split(Limit, Rows),
    {Page, Position(lists:last(Page))};
people_page(Rows, _, _) -> {Rows, null}.

%% The rows whose seal does not open, each as the condition that finds it. They
%% give no right. The service login cannot read the history of the grants.
-define(PEOPLE_NAMED, 100).
people_verify(Conn, {Schema, Seal}) ->
    lists:append([people_unread(Conn, Schema, Table, Seal) || Table <- [<<"kinds">>, <<"records">>, <<"keys">>, <<"tokens">>, <<"grants">>]])
        ++ people_nobodies(Conn, Schema, Seal)
        ++ people_said(Conn, Schema, Seal, all, fun({[Entity | _] = Row, Is, Wanted, _}, Bad) ->
            %% A row that does not open is named already.
            Bad ++ [<<(people_where(<<"records">>, [Entity]))/binary, " · Its name or whether everybody may see it is not what its last version says."/utf8>>
                    || Is =/= Wanted, people_line(Seal, Row) =/= invalid]
        end, []).

%% What PostgreSQL knows about a record from its value: whether everybody may see it, and the
%% digest of its name. The last version says both again. Only some kinds have either.
people_said(Conn, Schema, Seal, Only, Visit, Acc) ->
    Kinds = #{Number => K || Kind <- kinds(), #{tag := Tag} = K <- [kind(Kind)], Number <- [people_number(Seal, Tag)],
              case Only of all -> people_says(Seal, K) =/= <<>>; _ -> lists:member(Number, Only) end},
    Walk = fun() -> people_walk(Conn, 16, iolist_to_binary([
        "r.entity_key, r.kind, r.parent, r.above, r.shown, r.sealed, r.name, l.* FROM ", Schema, ".records AS r CROSS JOIN LATERAL (SELECT "
        ?AIV_COLUMNS " FROM ", Schema, ".ledger WHERE entity_key=r.entity_key ORDER BY revision DESC LIMIT 1) AS l WHERE r.kind IN (",
        lists:join($,, [integer_to_binary(Number) || Number <- maps:keys(Kinds)]), ")"
    ]), fun(Rows, Known) ->
        lists:foldl(fun([Entity, Number, Parent, Above, Shown, Sealed, Name | Frame], Now) ->
            K = maps:get(Number, Kinds),
            %% One that does not open is named with the rows of the ledger.
            case try pg_auth_frame(Seal, Frame) catch _:_ -> invalid end of
                invalid -> Now;
                {#{<<"key">> := Key, <<"value">> := Value}, _} ->
                    Visit({[Entity, Number, Parent, Above, Shown, Sealed], {Shown, Name},
                           {people_shown(K, Value), people_label(Seal, K, Parent, Value)}, <<(maps:get(name, K))/binary, "/", Key/binary>>}, Now)
            end
        end, Known, Rows)
    end, Acc) end,
    case map_size(Kinds) of 0 -> Acc; _ -> Walk() end.

%% The records about which these forms say something else than the table has, for the operator
%% who activates them. That connection holds the contract, so this one never looks at it.
people_corrected(Name, Numbers) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Name),
        Only = [list_to_integer(Number) || Number <- string:lexemes(Numbers, ",")],
        {ok, {told, All}} = pg_transaction(pg_connect("AIV_ADMIN_DATABASE_URL"), fun(Conn) ->
            pg_query(Conn, <<"SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY">>, []),
            {_, Seal} = pg_storage(Conn, Ns),
            people_said(Conn, pg_schema(Ns), Seal, Only, fun
                ({_, Same, Same, _}, Told) -> Told;
                ({[Entity, Number, Parent, Above, Was, _] = Row, _, {Shown, Digest}, Key}, {told, Told}) ->
                    %% Only the host makes the seal of the place, which covers `shown`.
                    Line = case Shown of
                        Was -> <<>>;
                        _ -> {Whole, Names} = people_line(Seal, Row), people_line_seal(Seal, Entity, Number, Parent, Above, Shown, Whole, Names)
                    end,
                    Hex = fun binary:encode_hex/1,
                    {told, [#{entity => Hex(Entity), kind => Number, shown => Shown, name => Hex(Digest), sealed => Hex(Line), key => Key} | Told]}
            end, {told, []})
        end, [{timeout, infinity}]),
        json:encode(All)
    end).

people_unread(Conn, Schema, Table, Seal) ->
    people_walk(Conn, 1000, people_rows(Schema, Table, Table),
        fun(Rows, Bad) -> Bad ++ [people_where(Table, Row) || Row <- Rows, people_open(Table, Seal, Row) =:= invalid] end, []).

%% Tokens and roles that open, of a number that has no row in `keys`. Nobody can say whose they
%% are, so they give no right.
people_nobodies(Conn, Schema, Seal) ->
    lists:append([people_walk(Conn, 1000, <<
        (people_columns(Table))/binary, " FROM ", Schema/binary, ".", Table/binary, " AS g WHERE NOT EXISTS (SELECT FROM ", Schema/binary,
        ".keys AS k WHERE k.holder='\\x02'::bytea || g.person)"
    >>, fun(Rows, Bad) ->
        Bad ++ [<<(people_where(Table, Row))/binary, " · The row of this person in keys is gone."/utf8>> || Row <- Rows, people_open(Table, Seal, Row) =/= invalid]
    end, []) || Table <- [<<"tokens">>, <<"grants">>]]).

%% Only a record that does not open stops the walk over the records. Name it then.
people_unread_records(Conn, Schema, Seals) ->
    people_walk(Conn, 16, <<?AIV_COLUMNS " FROM ", Schema/binary, ".ledger">>, fun(Rows, Bad) ->
        Bad ++ [people_where(<<"ledger">>, Row) || Row <- Rows, not lists:any(fun(Seal) ->
            try pg_auth_frame(Seal, Row) of _ -> true catch _:_ -> false end
        end, Seals)]
    end, []).

people_records(Conn, Schema, Seals, [], Walk) ->
    try
        N = Walk(),
        length(Seals) =:= 1 orelse people_rename(Conn, Schema, lists:last(Seals)),
        N
    catch error:Reason:Stack ->
        case people_unread_records(Conn, Schema, Seals) of
            [] -> erlang:raise(error, Reason, Stack);
            Bad -> throw({aiv_unreadable, Bad})
        end
    end;
people_records(Conn, Schema, Seals, Bad, _) ->
    throw({aiv_unreadable, Bad ++ people_unread_records(Conn, Schema, Seals)}).

%% With another key every name has another digest. Only the active forms say which field it is, so
%% the kinds of other ones stay without names until somebody activates those.
people_rename(Conn, Schema, New) ->
    Says = [Said || Kind <- kinds(), Said <- [people_says(New, kind(Kind))], Said =/= <<>>],
    #{rows := Rows} = pg_query(Conn, <<"SELECT kind FROM ", Schema/binary, ".kinds WHERE said=ANY($1::bytea[])">>, [Says]),
    people_said(Conn, Schema, New, [Number || [Number] <- Rows], fun({[Entity | _], _, {_, Name}, _}, done) ->
        pg_cached(Conn, <<"aiv_rename">>, <<"UPDATE ", Schema/binary, ".records SET name=$2 WHERE entity_key=$1">>, [Entity, Name]),
        done
    end, done).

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

people_columns(<<"kinds">>) -> <<"kind, parent, sealed">>;
people_columns(<<"records">>) -> <<"entity_key, kind, parent, above, shown, sealed">>;
people_columns(<<"keys">>) -> <<"holder, mark, sealed, name">>;
people_columns(<<"tokens">>) -> <<"token, person, sealed">>;
people_columns(<<"grants">>) -> <<"entity_key, person, role, kind, parent, sealed">>;
people_columns(<<"grant_history">>) -> <<"at::text, entity_key, person, role, actor, pg_catalog.timestamptz_send(at), sealed">>.

%% The row of the service is opened by whoever reads the others.
people_rows(Schema, Kind, Table) ->
    <<(people_columns(Kind))/binary, " FROM ", Schema/binary, ".", Table/binary,
      (case Kind of <<"keys">> -> <<" WHERE pg_catalog.substr(holder, 1, 1) <> '\\x01'::bytea">>; _ -> <<>> end)/binary>>.

people_open(<<"kinds">>, Seal, [Number, _, Sealed]) ->
    people_unseal(Seal, <<"kind">>, [<<Number:64>>], Sealed);
people_open(<<"records">>, Seal, Row) -> people_line(Seal, Row);
%% A digest in the wrong row is damage too, so the name inside has to make the same one.
people_open(<<"keys">>, Seal, [<<2, Person:16/binary>>, Mark, Sealed, Index]) ->
    case people_who(Seal, Person, [Mark, Sealed]) of
        #{name := Name, held := Keys} -> case people_index(Seal, Name) of Index -> Keys; _ -> invalid end;
        _ -> invalid
    end;
people_open(<<"keys">>, _, _) -> invalid;
people_open(<<"tokens">>, Seal, [Token, Person, Sealed]) -> people_text(people_token_open(Seal, Token, Person, Sealed));
people_open(<<"grants">>, Seal, Row) -> people_text(people_role_open(Seal, lists:droplast(Row), lists:last(Row)));
people_open(<<"grant_history">>, Seal, [_, Entity, Person, Role, Actor, At, Sealed]) ->
    people_text(seal_row_open(Seal, <<"history">>, people_change_bound(At, Entity, Person, Role, Actor), Sealed)).

people_text(error) -> invalid;
people_text(Text) -> Text.

people_where(Table, Row) ->
    Names = case Table of
        <<"kinds">> -> [<<"kind">>];
        <<"records">> -> [<<"entity_key">>];
        <<"keys">> -> [<<"holder">>];
        <<"tokens">> -> [<<"token">>];
        <<"grants">> -> [<<"entity_key">>, <<"person">>];
        <<"grant_history">> -> [<<"at">>, <<"entity_key">>, <<"person">>];
        <<"ledger">> -> [<<"request_id">>]
    end,
    Tests = [[Name, <<"='">>, case Value of
                 _ when is_integer(Value) -> integer_to_binary(Value);
                 _ when Name =:= <<"at">> -> Value;
                 _ -> [<<"\\x">>, binary:encode_hex(Value, lowercase)]
             end, <<"'">>] || {Name, Value} <- lists:zip(Names, lists:sublist(Row, length(Names)))],
    iolist_to_binary([Table, <<" WHERE ">>, lists:join(<<" AND ">>, Tests)]).

%% The old keys made every index and every seal of these rows. Open each one with them
%% and seal it with the new ones. The caller holds all tables until its commit.
people_tables(Schema) ->
    [[<<", ">>, Schema, $., Table] || Table <- [<<"kinds">>, <<"records">>, <<"people">>, <<"tokens">>, <<"grants">>, <<"grant_history">>]].

people_rotate(Conn, Schema, Old, New) ->
    #{rows := Parts} = pg_query(Conn, <<
        "SELECT c.relname FROM pg_catalog.pg_inherits i JOIN pg_catalog.pg_class c ON c.oid=i.inhrelid "
        "JOIN pg_catalog.pg_class h ON h.oid=i.inhparent JOIN pg_catalog.pg_namespace n ON n.oid=h.relnamespace "
        "WHERE n.nspname=$1 AND h.relname='grant_history' ORDER BY c.relname"
    >>, [Schema]),
    Kinds = people_rekind(Conn, Schema, Old, New),
    Bad = lists:append([people_reseal(Conn, Schema, Kind, Table, Old, New) || {Kind, Table} <-
        [{<<"records">>, <<"records">>}, {<<"keys">>, <<"keys">>}, {<<"tokens">>, <<"tokens">>}, {<<"grants">>, <<"grants">>}
         | [{<<"grant_history">>, Part} || [Part] <- Parts]]]),
    pg_query(Conn, <<"DELETE FROM ", Schema/binary, ".people">>, []),
    %% A row of a person holds their number and a count, and no name.
    pg_query(Conn, <<
        "INSERT INTO ", Schema/binary, ".people (person, kind, owned) SELECT person, kind, pg_catalog.count(*)::integer FROM ",
        Schema/binary, ".grants WHERE role=3 GROUP BY person, kind"
    >>, []),
    Kinds ++ Bad.

%% Another root wraps the row of each person again, and touches nothing else. Somebody new cannot
%% come in between: the caller holds the table, and requests go on reading it.
people_rewrap(Conn, Schema, Old, New) ->
    case people_reseal(Conn, Schema, <<"keys">>, <<"keys">>, Old, New) of
        [] -> ok;
        Bad -> throw({aiv_unreadable, Bad})
    end.

%% A service has few kinds, and the number of each comes from the key too.
people_rekind(Conn, Schema, Old, New) ->
    #{rows := Rows} = pg_query(Conn, <<"SELECT kind, parent, sealed, said FROM ", Schema/binary, ".kinds">>, []),
    Opened = [{Row, people_open(<<"kinds">>, Old, lists:droplast(Row))} || Row <- Rows],
    Numbers = #{Number => people_number(New, Tag) || {[Number | _], {Tag, _}} <- Opened},
    %% What these forms say, as it was and as it is now. Whatever an operator has not activated
    %% gets a digest that no forms have, so the next activation reads those records again.
    Says = #{{Tag, people_says(Old, K)} => people_says(New, K) || Kind <- kinds(), #{tag := Tag} = K <- [kind(Kind)]},
    Other = seal_index(New, <<"said">>, <<"other forms">>),
    [begin
        Next = maps:get(Number, Numbers),
        #{num_rows := 1} = pg_query(Conn, <<
            "UPDATE ", Schema/binary, ".kinds SET kind=$2, parent=$3, sealed=$4, said=$5 WHERE kind=$1"
        >>, [Number, Next, maps:get(Parent, Numbers, Parent), people_seal(New, <<"kind">>, [<<Next:64>>], Tag, Type), maps:get({Tag, Said}, Says, Other)])
    end || {[Number, Parent, _, Said], {Tag, Type}} <- Opened],
    [people_where(<<"kinds">>, Row) || {Row, invalid} <- Opened].

people_reseal(Conn, Schema, Kind, Table, Old, New) ->
    %% The old values that find a row, and the new ones. A partition of the history has
    %% no key, and no policy that would keep PostgreSQL from going straight to a place.
    {Place, Find, Set, Count} = case Kind of
        <<"keys">> -> {fun([Holder | _]) -> [Holder] end, <<"t.holder=x.a">>, <<"mark=x.b, sealed=x.c, name=x.d">>, 4};
        <<"tokens">> -> {fun([Token | _]) -> [Token] end, <<"t.token=x.a">>, <<"token=x.b, sealed=x.c">>, 3};
        %% The names above one after the other, because an array cannot hold arrays of any length.
        <<"records">> -> {fun([Entity | _]) -> [Entity] end, <<"t.entity_key=x.a">>,
                          <<"entity_key=x.b, kind=x.f, parent=x.c, above=ARRAY(SELECT substr(x.d,i*32+1,32) "
                            "FROM generate_series(0,octet_length(x.d)/32-1) AS i ORDER BY i), sealed=x.e, name=''">>, 6};
        <<"grants">> -> {fun([Entity, Person | _]) -> [Entity, Person] end,
                         <<"t.entity_key=x.a AND t.person=x.b">>,
                         <<"entity_key=x.c, parent=x.d, sealed=x.e, kind=x.f">>, 6};
        <<"grant_history">> -> {none, <<"t.ctid=x.a::tid">>, <<"entity_key=x.b, sealed=x.c">>, 3}
    end,
    Letters = lists:sublist([<<"a">>, <<"b">>, <<"c">>, <<"d">>, <<"e">>, <<"f">>], Count),
    Types = [case {Place, N} of {none, 1} -> <<"text">>; {_, 6} -> <<"bigint">>; _ -> <<"bytea">> end || N <- lists:seq(1, Count)],
    Arrays = [[<<"unnest($">>, integer_to_binary(N), <<"::">>, Type, <<"[])">>] || {N, Type} <- lists:enumerate(Types)],
    Update = iolist_to_binary([<<"UPDATE ">>, Schema, $., Table, <<" AS t SET ">>, Set, <<" FROM ROWS FROM (">>,
        lists:join($,, Arrays), <<") AS x(">>, lists:join($,, Letters), <<") WHERE ">>, Find]),
    From = <<"ctid::text, ", (people_rows(Schema, Kind, Table))/binary>>,
    people_walk(Conn, 1000, From, fun(Rows, Bad) ->
        {Good, Unread} = lists:partition(fun({_, _, Open}) -> Open =/= invalid end,
            [{At, Row, people_open(Kind, Old, Row)} || [At | Row] <- Rows]),
        Places = case Kind of <<"grants">> -> people_places(Conn, Schema, New, [Whole || {_, _, Whole} <- Good]); _ -> #{} end,
        Next = [case Place of none -> [At]; _ -> Place(Row) end ++ people_renew(Kind, New, Row, Open, Places)
                || {At, Row, Open} <- Good],
        Size = length(Next),
        #{num_rows := Size} = pg_cached(Conn, <<"aiv_reseal">>, Update,
            [[lists:nth(N, Values) || Values <- Next] || N <- lists:seq(1, Count)]),
        Bad ++ [people_where(Kind, Row) || {_, Row, _} <- Unread]
    end, []).

%% Where the records of these roles lie. The records have their new names already.
people_places(Conn, Schema, New, Wholes) ->
    #{rows := Rows} = pg_cached(Conn, <<"aiv_places">>, <<
        "SELECT entity_key, parent FROM ", Schema/binary, ".records WHERE entity_key=ANY($1::bytea[])"
    >>, [lists:usort([seal_index(New, <<"entity">>, Whole) || Whole <- Wholes])]),
    maps:from_list([{Entity, Parent} || [Entity, Parent] <- Rows]).

people_renew(<<"records">>, New, [_, _, _, _, Shown, _], {Whole, Names}, _) ->
    [Entity | Above] = [seal_index(New, <<"entity">>, Name) || Name <- [Whole | Names]],
    {Parent, Number} = {people_parent(Above), people_kind_of(New, Whole)},
    [Entity, Parent, iolist_to_binary(Above), people_line_seal(New, Entity, Number, Parent, Above, Shown, Whole, Names), Number];
people_renew(<<"keys">>, New, [<<2, Person:16/binary>> | _], Keys, _) ->
    people_held(New, Person, seal_beside(New, Keys));
people_renew(<<"tokens">>, New, [_, Person, _], Digest, _) ->
    Token = crypto:hash(sha256, people_token(New, Digest)),
    [Token, people_token_seal(New, Token, Person, Digest)];
people_renew(<<"grants">>, New, [_, Person, Role | _], Whole, Places) ->
    Entity = seal_index(New, <<"entity">>, Whole),
    {Number, Parent} = {people_kind_of(New, Whole), maps:get(Entity, Places, <<>>)},
    [Entity, Parent, people_role_seal(New, [Entity, Person, Role, Number, Parent], Whole), Number];
people_renew(<<"grant_history">>, New, [_, _, Person, Role, Actor, At, _], Whole, _) ->
    Entity = seal_index(New, <<"entity">>, Whole),
    [Entity, seal_row(New, <<"history">>, people_change_bound(At, Entity, Person, Role, Actor), Whole)].

people_kind_of(Seal, Whole) ->
    [Tag, _] = binary:split(Whole, <<0>>),
    people_number(Seal, Tag).

%% One line for each person whom the service knows, also without a token or a role. A row that does
%% not open has no name.
people_list(Name) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Name),
        Schema = pg_schema(Ns),
        Pool = pg_connect("AIV_ADMIN_DATABASE_URL"),
        {ok, ok} = pg_transaction(Pool, fun(Conn) ->
            pg_snapshot(Conn, Schema),
            pg_audit(Conn, Ns),
            {_, Seal} = pg_storage(Conn, Ns),
            _ = pg_contract(Conn, Schema, Seal, <<"repeatable read">>),
            %% The subquery makes the number, for the same reason as in people_row_of/3.
            people_walk(Conn, 500, <<
                "k.holder, k.mark, k.sealed, (SELECT pg_catalog.count(*) FROM ", Schema/binary, ".grants AS o WHERE o.person=k.person AND o.role=3), "
                "(SELECT pg_catalog.count(*) FROM ", Schema/binary, ".tokens AS c WHERE c.person=k.person) "
                "FROM (SELECT holder, mark, sealed, pg_catalog.substr(holder, 2) AS person FROM ", Schema/binary, ".keys OFFSET 0) AS k "
                "WHERE k.holder<>'\\x01", (binary:encode_hex(<<0:128>>))/binary, "'::bytea"
            >>, fun(Rows, ok) -> file:write(standard_io, [people_told(Seal, Row) || Row <- Rows]) end, ok)
        end, [{timeout, infinity}]),
        <<>>
    end).

people_told(Seal, [<<_, Person/binary>>, Mark, Sealed, Owned, Tokens]) ->
    Name = case people_who(Seal, Person, [Mark, Sealed]) of #{name := Own} -> Own; _ -> null end,
    [encode_reply(#{<<"person">> => Name, <<"tokens">> => Tokens, <<"records">> => Owned}), $\n].

%% Each request opens the row of whoever asks, so the keys of the service have the wrapping of the
%% root beside them. The root itself is not in there.
people_wraps(Seal, Root, Scope) -> Seal#{wraps => seal_wraps(Root, Scope, aiv_shape())}.
-else.
pg_requests(Pool, _) -> Pool.
people_verify(_, _) -> [].
people_records(_, _, _, [], Walk) -> Walk().
people_tables(_) -> [].
people_rotate(_, _, _, _) -> [].
people_rewrap(_, _, _, _) -> ok.
people_wraps(Seal, _, _) -> Seal.
-endif.
