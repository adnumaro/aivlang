-ifdef(AIV_DOCUMENTS).
%% A project's grant protects its metadata, each independent document and
%% all derived indexes. Storage identifiers never come from the HTTP path.
doc_hash(Parts) ->
    binary:encode_hex(crypto:hash(sha256, [<<"aiv/documents/v1">>, 0,
        lists:join(0, Parts)]), lowercase).

%% The movable profile can identify every revision of a project after
%% authentication, even where today's catalog no longer names the entity.
%% Only the keyed digest of the complete identifier is visible to SQL.
-ifdef(AIV_REBALANCE).
doc_prefix(Key) -> doc_hash([<<"scope">>, Key]).
doc_physical(Key, Parts) -> <<(doc_prefix(Key))/binary, (doc_hash(Parts))/binary>>.
-else.
doc_physical(_, Parts) -> doc_hash(Parts).
-endif.

doc_project_key(Key) -> doc_physical(Key, [<<"project">>, Key]).
doc_room_key(Key, Name, Id) -> doc_key(Key, Name, Id).

doc_key(Key, Name, Id) -> doc_physical(Key, [<<"document">>, Key, Name, Id]).
doc_catalog(Key, Name) -> doc_physical(Key, [<<"catalog">>, Key, Name]).
doc_links(Key, {Name, Id}, Source) ->
    doc_physical(Key, [<<"links">>, Key, Name, Id, Source]).

doc_route(Key, [Segment]) ->
    [Name | Tail] = binary:split(Segment, <<"?">>),
    case is_map_key(Name, web_documents()) of
        true -> {document, Key, Name, {list, doc_args(Tail)}};
        false -> missing
    end;
doc_route(Key, [Name, Id | Tail]) ->
    case is_map_key(Name, web_documents()) of
        false -> missing;
        true ->
            match = web_key(Id),
            case Tail of
                [] -> {document, Key, Name, {read, Id}};
                [<<"changes">>] -> {document, Key, Name, {changes, Id}};
                [<<"references">>] -> {document, Key, Name, {references, Id, []}};
                [<<"references?", Query/binary>>] ->
                    {document, Key, Name, {references, Id, doc_args([Query])}};
                [<<"events">>] -> live_route(events, Key, Name, Id);
                [<<"presence">>] -> live_route(presence, Key, Name, Id);
                _ -> missing
            end
    end.

doc_args([]) -> [];
doc_args([Query]) -> binary:split(Query, <<"&">>, [global]).

doc_handle({changes, Item}, 'POST', _, Body, Call) ->
    #{<<"id">> := Id, <<"version">> := V, <<"changes">> := Changes} = Input = Body(),
    3 = map_size(Input),
    match = identifier(Id),
    true = is_integer(V) andalso V >= 0 andalso V < 9223372036854775807,
    true = is_list(Changes) andalso Changes =/= [] andalso length(Changes) =< 64,
    Call({changes, Item, Id, V, Changes});
doc_handle({changes, _}, _, _, _, _) ->
    {{405, <<"POST">>}, #{<<"error">> => <<"method">>}};
doc_handle(Op, 'GET', Headers, _, Call) ->
    <<"0">> = maps:get(<<"content-length">>, Headers, <<"0">>),
    case Op of
        {list, Args} -> Call({list, lists:foldl(fun web_param/2, #{}, Args)});
        {references, Id, Args} ->
            Call({references, Id, lists:foldl(fun doc_param/2, #{}, Args)});
        {read, _} -> Call(Op)
    end;
doc_handle(_, _, _, _, _) ->
    {{405, <<"GET">>}, #{<<"error">> => <<"method">>}}.

doc_cursor(Parts) ->
    base64:encode(binary:join(Parts, <<0>>), #{mode => urlsafe, padding => false}).

doc_param(<<"after=", Data/binary>>, Params) when not is_map_key('after', Params) ->
    true = byte_size(Data) =< 604,
    Bytes = base64:decode(Data, #{mode => urlsafe, padding => false}),
    [Name, Item, Collection, Field, Id] = Parts = binary:split(Bytes, <<0>>, [global]),
    Data = doc_cursor(Parts),
    [match = re:run(S, <<"\\A[a-z][a-z0-9_]{0,63}\\z">>, [{capture, none}])
        || S <- [Name, Collection, Field]],
    match = web_key(Item),
    match = web_key(Id),
    Params#{'after' => Parts};
doc_param(Param, Params) -> web_param(Param, Params).

%% Both the HTTP root and the authenticated pipe use this boundary. Metadata
%% is immutable, so the vote can use it without a project-wide write lock.
doc_project(Bytes) ->
    Parsed = gate_parse(Bytes),
    Key = case Parsed of
        {read, K} -> K;
        {write, #{<<"key">> := K}} -> K
    end,
    Physical = doc_project_key(Key),
    {Key, fun(Directory, Ns, Digest, Live) ->
        {Actor, Role, _} = gate_actor(Directory, Ns, Digest, Key, Live),
        case Parsed of
            {read, _} ->
                {V, State} = row(Physical, Live),
                {#{<<"key">> => Key, <<"version">> => V,
                   <<"value">> => gate_read(Role, State)}, read};
            {write, #{<<"id">> := Id, <<"version">> := V, <<"value">> := Value} = Command} ->
                gate_require(Role =:= owner andalso V =:= 0),
                gate_require(map_size(maps:with(maps:keys(web_collections()), Value)) =:= 0),
                Bound = Command#{<<"key">> := Physical, <<"actor">> => Actor,
                                 <<"id">> := gate_request(Actor, Id)},
                case check(Bound, Live) of
                    replay -> {receipt(Command), replay};
                    {new, Previous} ->
                        ok = related_capacity(Value, web_collections()),
                        ok = gate_vote(Command#{<<"value">> := doc_context(Value)}, Previous),
                        ok = doc_creation_lock(Live),
                        _ = persist(Bound, Live),
                        {receipt(Command), commit};
                    _ -> throw(aiv_denied)
                end
        end
    end}.

-ifdef(AIV_SHARDS).
doc_creation_lock(Live) -> shard_membership(create, Live).
-else.
doc_creation_lock(_) -> ok.
-endif.

%% Empty lists are part of the local Aiv vote, never placeholders the
%% client has to send or a reader might mistake for the project's contents.
doc_context(Metadata) ->
    maps:merge(Metadata, maps:map(fun(_, _) -> [] end, web_collections())).

doc_action(Key, Name, Operation, Actor, Role, Live) ->
    Members = gate_lookup(Name, web_documents()),
    gate_require(is_map_key(Name, gate_read(Role, #{Name => true}))),
    case Operation of
        {read, Id} -> doc_read(Key, Name, Id, Role, Live);
        {references, Id, Params} -> doc_references(Key, Name, Id, Params, Role, Live);
        {list, Params} -> doc_list(Key, Name, Params, Live);
        {changes, Id, Request, Base, Changes} ->
            Spec = maps:with(maps:keys(Members), web_collections()),
            Ops = related_ops(Changes, Role, Spec),
            Physical = doc_key(Key, Name, Id),
            StoredId = doc_hash([<<"request">>, Actor, Physical, Request]),
            Ask = {batch, Base, Changes},
            {postgres, Conn, Ledger} = Live,
            case pg_receipt(Conn, Ledger, StoredId, Physical) of
                {#{<<"key">> := Physical, <<"actor">> := Actor, <<"asked">> := Asked} = Saved, [_, Part]} ->
                    gate_require(Asked =:= seal_asked(Part, Ask)),
                    {receipt(Saved#{<<"key">> := Key, <<"id">> := Request}), replay};
                none ->
                    {V, Previous} = row(Physical, Live),
                    case doc_base(Ops, Physical, Name, Base, V, Previous, Live) of
                        conflict -> {#{<<"error">> => <<"conflict">>, <<"version">> => V}, conflict};
                        ok ->
                            Cmd = #{<<"key">> => Key, <<"version">> => V, <<"id">> => Request},
                            Storage = Cmd#{<<"key">> := Physical, <<"id">> := StoredId,
                                           <<"actor">> => Actor, <<"asked">> => Ask},
                            doc_commit(Name, Id, Members, Ops, Previous, Cmd, Storage, Live)
                    end;
                _ -> throw(aiv_denied)
            end
    end.

doc_read(Key, Name, Id, Role, Live) ->
    {V, Value} = row(doc_key(Key, Name, Id), Live),
    case maps:get(Name, Value, []) of
        [] -> {#{<<"error">> => <<"missing">>}, missing};
        [#{<<"id">> := Id}] ->
            {#{<<"key">> => Key, <<"version">> => V, <<"value">> => gate_read(Role, Value)}, read}
    end.

doc_base(_, _, _, 0, 0, _, _) -> ok;
doc_base(_, _, _, 0, _, _, _) -> conflict;
doc_base(_, _, _, _, 0, _, _) -> conflict;
doc_base(Ops, Physical, Name, Base, V, Previous, Live) ->
    case maps:get(Name, Previous) of
        [] -> conflict;
        [_] ->
            case lists:all(fun({_, _, Op}) -> is_tuple(Op) end, Ops) of
                true -> related_base(Ops, Physical, Base, V, Previous, Live);
                false when Base =:= V -> ok;
                false -> conflict
            end
    end.

doc_commit(Name, Id, Members, Ops, Previous,
           #{<<"key">> := Key, <<"version">> := V} = Cmd, Storage, Live) ->
    {ParentV, Parent} = row(doc_project_key(Key), Live),
    gate_require(ParentV =:= 1),
    Empty = maps:map(fun(_, _) -> [] end, Members),
    Old = case V of 0 -> Empty; _ -> Previous end,
    Next = lists:foldl(fun related_apply/2, Old, Ops),
    Action = case maps:get(Name, Next) of
        [#{<<"id">> := Id}] when V =:= 0 -> create;
        [#{<<"id">> := Id}] -> update;
        [] when V > 0, Next =:= Empty -> remove;
        _ -> throw(aiv_denied)
    end,
    ok = doc_validate(Id, Members, Next),
    %% The application sees metadata plus precisely one document, with all
    %% unrelated lists empty. Only the local lists enter this history frame.
    Context = doc_context(Parent),
    Prior = case V of 0 -> #{}; _ -> maps:merge(Context, Old) end,
    ok = gate_vote(Cmd#{<<"value">> => maps:merge(Context, Next)}, Prior),
    ok = doc_indexes(Key, {Name, Id}, Action, Old, Next, Storage, Live),
    Bound = Storage#{<<"value">> => Next},
    _ = persist(Bound, Live),
    case is_map_key(Name, web_rooms()) of
        true -> ok = live_commit(Bound, Old, Live);
        false -> ok
    end,
    {receipt(Cmd), commit}.

doc_validate(Id, Members, Value) ->
    Specs = web_collections(),
    Local = maps:map(fun(Name, Within) ->
        {Limit, Writer, Refs} = maps:get(Name, Specs),
        case Within of
            <<>> -> ok;
            _ -> gate_require(lists:all(fun(Row) -> gate_lookup(Within, Row) =:= Id end,
                                       maps:get(Name, Value)))
        end,
        {Limit, Writer, maps:filter(fun(_, Target) ->
            not is_map_key(Target, web_documents())
        end, Refs)}
    end, Members),
    related_local_links(Value, Local).

%% The main request and document are locked by pg_receipt. Only a change to
%% membership or an external link needs secondary locks. Acquire *all*
%% secondary locks in sorted order before consulting a target or its index.
%% A concurrent delete takes the same lock as its incoming link writers.
doc_lock(Physical, Seal) ->
    <<Lock:32/signed, _/binary>> = seal_index(Seal, <<"document-index">>, Physical),
    Lock.

doc_shared(Physical, {postgres, Conn, {_, Seal}}) ->
    pg_cached(Conn, <<"aiv_doc_shared">>,
        <<"SELECT pg_catalog.pg_advisory_xact_lock_shared(1095325203, $1)">>,
        [doc_lock(Physical, Seal)]),
    ok.

doc_locks([], _) -> ok;
doc_locks(Keys, {postgres, Conn, {_, Seal}}) ->
    Locks = lists:usort([doc_lock(Key, Seal) || Key <- Keys]),
    pg_cached(Conn, <<"aiv_doc_locks">>, <<
        "SELECT pg_catalog.pg_advisory_xact_lock(1095325203, k) "
        "FROM pg_catalog.unnest($1::integer[]) AS t(k) ORDER BY k"
    >>, [Locks]),
    ok.

doc_list(Key, Name, Params, {postgres, Conn, {Schema, Seal}} = Live) ->
    %% Listing needs proof that the project exists, never its title or
    %% other (potentially large) immutable metadata.
    Physical = doc_project_key(Key),
    Entity = seal_index(Seal, <<"entity">>, Physical),
    case pg_cached(Conn, <<"aiv_doc_project_revision">>, <<
        "SELECT ", (pg_page_columns())/binary, " FROM ", Schema/binary,
        ".ledger AS l WHERE l.entity_key=$1 ORDER BY l.revision DESC LIMIT 1"
    >>, [Entity]) of
        #{rows := []} -> {#{<<"error">> => <<"missing">>}, missing};
        #{rows := [Frame]} ->
            #{<<"version">> := 0} = pg_page_head(Seal, Physical, Frame),
            doc_page(Key, Name, Params, Live)
    end.

doc_page(Key, Name, Params, Live) ->
    Catalog = doc_catalog(Key, Name),
    doc_shared(Catalog, Live),
    {_, State} = row(Catalog, Live),
    After = maps:get('after', Params, <<>>),
    Limit = maps:get(limit, Params, web_collection_default()),
    Ids = lists:sublist([Id || Id <- maps:get(<<"ids">>, State, []), Id > After], Limit + 1),
    {Page, read} = web_page_keys(Ids, Limit, fun(Id) -> doc_key(Key, Name, Id) end, Live),
    Items = [#{<<"id">> => Id, <<"version">> => V}
             || #{<<"key">> := Id, <<"version">> := V} <- maps:get(<<"items">>, Page)],
    %% A missing row, even the lookahead, contradicts the sealed catalog.
    true = [Id || #{<<"id">> := Id} <- Items] =:= lists:sublist(Ids, Limit),
    true = (maps:get(<<"next">>, Page) =/= null) =:= (length(Ids) > Limit),
    {Page#{<<"items">> := Items}, read}.

%% Derived objects are encrypted append-only ledger entities. They use a
%% disjoint request space and participate in audit, key rotation and rollback.
doc_store(Physical, Version, Value, #{<<"id">> := Request, <<"actor">> := Actor}, Live) ->
    Id = doc_hash([<<"index-write">>, Request, Physical]),
    _ = persist(#{<<"key">> => Physical, <<"version">> => Version, <<"id">> => Id,
                       <<"actor">> => Actor, <<"value">> => Value}, Live),
    ok.

doc_membership(update, _, _, _, _, _) -> ok;
doc_membership(Action, Catalog, Name, Id, Storage, Live) ->
    {V, State} = row(Catalog, Live),
    Ids = maps:get(<<"ids">>, State, []),
    Next = case Action of
        create ->
            {Limit, _, _} = maps:get(Name, web_collections()),
            gate_require(length(Ids) < Limit andalso not lists:member(Id, Ids)),
            lists:sort([Id | Ids]);
        remove ->
            true = lists:member(Id, Ids),
            lists:delete(Id, Ids)
    end,
    doc_store(Catalog, V, #{<<"ids">> => Next}, Storage, Live).

%% Within links and references to this document's own root are local.
%% A reverse index is split by source root so reading a private source is
%% unnecessary even for determining a page boundary or its revision.
doc_edges({Name, Id} = Source, Value) ->
    Specs = web_collections(),
    Roots = web_documents(),
    Edges = [{{Target, Dest}, #{<<"document">> => Name, <<"item">> => Id,
            <<"collection">> => From, <<"field">> => Field, <<"id">> => Item}}
        || From := Rows <- Value, {_, _, Refs} <- [maps:get(From, Specs)],
           Field := Target <- Refs, is_map_key(Target, Roots),
           #{<<"id">> := Item} = Row <- Rows, Dest <- [maps:get(Field, Row)],
           Dest =/= null, {Target, Dest} =/= Source],
    maps:map(fun(_, Uses) -> lists:sort(Uses) end,
        maps:groups_from_list(fun({Dest, _}) -> Dest end, fun({_, Use}) -> Use end, Edges)).

%% Only buckets with a declared path to the target can contain uses.
%% Ownership links are local and never create reverse index entries.
doc_sources(Target, Roots) ->
    Specs = web_collections(),
    [Root || Root := Members <- Roots,
        lists:any(fun({Name, Within}) ->
            {_, _, Refs} = maps:get(Name, Specs),
            lists:member(Target, maps:values(maps:remove(Within, Refs)))
        end, maps:to_list(Members))].

doc_indexes(Key, {Name, Id} = Source, Action, Old, Next, Storage, Live) ->
    Before = doc_edges(Source, Old),
    After = doc_edges(Source, Next),
    Changed = [Target || Target <- maps:keys(maps:merge(Before, After)),
                        maps:get(Target, Before, []) =/= maps:get(Target, After, [])],
    %% Bound lock acquisition and index work even for densely linked items.
    gate_require(length(Changed) =< web_doc_targets()),
    lists:foreach(fun({_, Dest}) -> related_id(Dest) end, Changed),
    Catalog = doc_catalog(Key, Name),
    Extra = case Action of
        update -> [];
        create -> [Catalog];
        remove -> [Catalog, doc_key(Key, Name, Id)]
    end,
    doc_locks(Extra ++ [doc_key(Key, T, D) || {T, D} <- Changed], Live),
    case Action of
        remove ->
            lists:foreach(fun(Root) ->
                {_, Index} = row(doc_links(Key, Source, Root), Live),
                gate_require(maps:get(<<"uses">>, Index, []) =:= [])
            end, doc_sources(Name, web_documents()));
        _ -> ok
    end,
    ok = doc_membership(Action, Catalog, Name, Id, Storage, Live),
    lists:foreach(fun({T, D} = Target) ->
        {_, TargetValue} = row(doc_key(Key, T, D), Live),
        gate_require(maps:get(T, TargetValue, []) =/= []),
        Physical = doc_links(Key, Target, Name),
        {V, Index} = row(Physical, Live),
        {Mine, Others} = lists:partition(fun(Use) -> maps:get(<<"item">>, Use) =:= Id end,
                                       maps:get(<<"uses">>, Index, [])),
        true = lists:sort(Mine) =:= maps:get(Target, Before, []),
        Uses = maps:get(Target, After, []) ++ Others,
        gate_require(length(Uses) =< web_doc_uses()),
        ok = doc_store(Physical, V, #{<<"uses">> => Uses}, Storage, Live)
    end, Changed).

doc_position(Use) ->
    [maps:get(K, Use) || K <- [<<"document">>, <<"item">>, <<"collection">>,
                              <<"field">>, <<"id">>]].

doc_references(Key, Name, Id, Params, Role, Live) ->
    doc_shared(doc_key(Key, Name, Id), Live),
    case doc_read(Key, Name, Id, Role, Live) of
        {_, missing} = Missing -> Missing;
        {_, read} ->
            Roots = doc_sources(Name, gate_read(Role, web_documents())),
            After = maps:get('after', Params, []),
            Limit = maps:get(limit, Params, web_collection_default()),
            %% Retain at most one extra page entry across source buckets.
            {V, Page} = lists:foldl(fun(Root, {Count, Acc}) ->
                {Revision, Index} = row(doc_links(Key, {Name, Id}, Root), Live),
                Items = [{Pos, Use} || Use <- maps:get(<<"uses">>, Index, []),
                          Pos <- [doc_position(Use)], Pos > After],
                {Count + Revision, lists:sublist(lists:sort(Acc ++ Items), Limit + 1)}
            end, {0, []}, Roots),
            Rows = lists:sublist(Page, Limit),
            Cursor = case length(Page) > Limit of
                true -> doc_cursor(element(1, lists:last(Rows)));
                false -> null
            end,
            {#{<<"key">> => Key, <<"version">> => V, <<"next">> => Cursor,
               <<"items">> => [Use || {_, Use} <- Rows]}, read}
    end.
-else.
doc_project_key(Key) -> Key.
doc_room_key(Key, _, _) -> Key.
doc_route(_, _) -> missing.
doc_handle(_, _, _, _, _) -> throw(aiv_denied).
doc_action(_, _, _, _, _, _) -> throw(aiv_denied).
doc_project(_) -> throw(aiv_denied).
-endif.
