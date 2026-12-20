-ifdef(AIV_RELATED).
%% Only statically declared fields have paths. Filtering runs on the caller's
%% authorized projection. Never look up a destination in another root.
related_route(Key, <<"changes">>) ->
    case map_size(web_collections()) of
        0 -> missing;
        _ -> {changes, Key}
    end;
related_route(Key, Segment) ->
    [Name | Tail] = binary:split(Segment, <<"?">>),
    case is_map_key(Name, web_collections()) of
        true ->
            Args = case Tail of
                [] -> [];
                [Query] -> binary:split(Query, <<"&">>, [global])
            end,
            {items, Key, Name, Args};
        false -> missing
    end.

related_item(Key, Name, Id, []) -> {item, Key, Name, Id};
related_item(Key, Name, Id, [<<"presence">>]) -> live_route(presence, Key, Name, Id);
related_item(Key, Name, Id, [<<"events">>]) -> live_route(events, Key, Name, Id);
related_item(Key, Name, Id, [<<"references">>]) -> {references, Key, Name, {Id, []}};
related_item(Key, Name, Id, [<<"references?", Query/binary>>]) ->
    {references, Key, Name, {Id, binary:split(Query, <<"&">>, [global])}};
related_item(_, _, _, _) -> missing.

%% The first two segments cannot contain dots. The remaining bytes form
%% one complete ID, which can itself contain dots.
related_cursor(<<"after=", Cursor/binary>>, Acc) when not is_map_key('after', Acc) ->
    [Collection, Rest] = binary:split(Cursor, <<".">>),
    [Field, Id] = binary:split(Rest, <<".">>),
    [match = re:run(Segment, <<"\\A[a-z][a-z0-9_]{0,63}\\z">>, [{capture, none}])
        || Segment <- [Collection, Field]],
    match = web_key(Id),
    Acc#{'after' => Cursor};
related_cursor(Param, Acc) -> web_param(Param, Acc).

related_arg(item, _, Id) -> Id;
related_arg(references, Name, {Id, Args}) ->
    {Name, Id, lists:foldl(fun related_cursor/2, #{}, Args)};
related_arg(items, Name, Args) ->
    {_, _, Refs} = maps:get(Name, web_collections()),
    lists:foldl(fun(Param, Acc) ->
        case binary:split(Param, <<"=">>) of
            [Field, Id] when is_map_key(Field, Refs), not is_map_key(filter, Acc) ->
                match = web_key(Id),
                Acc#{filter => {Field, Id}};
            _ -> web_param(Param, Acc)
        end
    end, #{}, Args).

related_read(Key, Name, Kind, Arg, Call) ->
    Params = related_arg(Kind, Name, Arg),
    case web_read(Key, Call) of
        {200, #{<<"value">> := Value} = Reply} ->
            case maps:find(Name, Value) of
                error -> {403, #{<<"error">> => <<"denied">>}};
                {ok, Rows} ->
                    related_reply(Kind, Params, Rows, Value, maps:remove(<<"value">>, Reply))
            end;
        Other -> Other
    end.

related_reply(item, Id, Rows, _, Reply) ->
    case [Row || #{<<"id">> := Key} = Row <- Rows, Key =:= Id] of
        [Row] -> {200, Reply#{<<"value">> => Row}};
        [] -> web_missing()
    end;
related_reply(references, {Name, Id, Params}, Rows, Value, Reply) ->
    case lists:any(fun(Row) -> maps:get(<<"id">>, Row) =:= Id end, Rows) of
        false -> web_missing();
        true ->
            %% Enumerate only fields present in the filtered snapshot. This
            %% also excludes hidden links from the pagination lookahead.
            Entries = [{<<From/binary, $., Field/binary, $., Source/binary>>,
                        #{<<"collection">> => From, <<"field">> => Field, <<"id">> => Source}}
                || From := {_, _, Refs} <- web_collections(),
                   Field := Target <- Refs, Target =:= Name,
                   #{<<"id">> := Source} = Row <- maps:get(From, Value, []),
                   maps:get(Field, Row) =:= Id],
            related_page(Entries, Params, Reply)
    end;
related_reply(items, Params, Rows, _, Reply) ->
    Matches = case maps:find(filter, Params) of
        error -> Rows;
        {ok, {Field, Target}} -> [Row || Row <- Rows, maps:get(Field, Row) =:= Target]
    end,
    related_page([{Id, Row} || #{<<"id">> := Id} = Row <- Matches], Params, Reply).

related_page(Entries, Params, Reply) ->
    After = maps:get('after', Params, <<>>),
    Limit = maps:get(limit, Params, web_collection_default()),
    Sorted = lists:keysort(1, [Pair || {Cursor, _} = Pair <- Entries, Cursor > After]),
    {Items, Next} = case length(Sorted) > Limit of
        true ->
            Page = lists:sublist(Sorted, Limit),
            {Page, element(1, lists:last(Page))};
        false -> {Sorted, null}
    end,
    {200, Reply#{<<"items">> => [Row || {_, Row} <- Items], <<"next">> => Next}}.

%% Build indexes once from the complete proposed value, including untouched
%% lists. A forward reference can be satisfied later in the same batch.
related_validate(Value, Spec) ->
    ok = related_capacity(Value, Spec),
    related_local_links(Value, Spec).

related_local_links(Value, Spec) ->
    Indexes = maps:map(fun(Name, {Limit, _, _}) ->
        Rows = gate_lookup(Name, Value),
        gate_require(is_list(Rows) andalso length(Rows) =< Limit),
        lists:foldl(fun(Row, Ids) ->
            gate_require(is_map(Row)),
            Id = gate_lookup(<<"id">>, Row),
            related_id(Id),
            gate_require(not is_map_key(Id, Ids)),
            Ids#{Id => true}
        end, #{}, Rows)
    end, Spec),
    maps:foreach(fun(Name, {_, _, Refs}) ->
        lists:foreach(fun(Row) ->
            maps:foreach(fun(Field, Target) ->
                case gate_lookup(Field, Row) of
                    null -> ok; %% The typed decoder enforces nullability.
                    Id -> gate_require(is_map_key(Id, maps:get(Target, Indexes)))
                end
            end, Refs)
        end, maps:get(Name, Value))
    end, Spec).

related_id(Id) ->
    try web_key(Id) of match -> ok
    catch error:_ -> throw(aiv_denied) end.

%% Never let editors probe the length of hidden data by filling the frame.
%% Reserve space for the request, actor, version and operation commitment.
related_capacity(Value, Spec) ->
    case lists:keymember(editor, 2, maps:values(Spec)) of
        false -> ok;
        true ->
            Shared = gate_read(editor, Value),
            Hidden = maps:without(maps:keys(Shared), Value),
            Limit = (?MAX_FRAME div 2) - 1024,
            gate_require(iolist_size(json:encode(Shared)) =< Limit),
            gate_require(iolist_size(json:encode(Hidden)) =< Limit)
    end.

%% Authorize every operation before looking up even an old receipt. Bind
%% the exact ordered intent inside the seal so that a retry does not have
%% to reapply a deletion or assume the root still has its old version.
related_changes({changes, Key, Id, V, Changes}, Actor, Role, StoredId, Live) ->
    Spec = web_collections(),
    Ops = related_ops(Changes, Role, Spec),
    related_write(Key, Id, V, Changes, Ops, Actor, StoredId, Live).

related_ops(Changes, Role, Spec) ->
    {Ops, _} = lists:mapfoldl(fun(Change, Seen) ->
        {Name, Item, Action} = related_op(Change),
        {_, Writer, _} = gate_lookup(Name, Spec),
        gate_require(Role =:= owner orelse Writer =:= Role),
        related_id(Item),
        gate_require(not is_map_key({Name, Item}, Seen)),
        {{Name, Item, Action}, Seen#{{Name, Item} => true}}
    end, #{}, Changes),
    Ops.

related_write(Key, Id, V, Changes, Ops, Actor, StoredId, Live) ->
    %% A rebased receipt stores the actual prior revision. Bind its original
    %% base to the intent as well. Preserve existing strict batch receipts.
    HasEdit = lists:any(fun({_, _, Op}) -> is_tuple(Op) end, Ops),
    Intent = case HasEdit of
        true -> [<<"aiv/related/v1/edits">>, 0, <<V:64>>];
        false -> [<<"aiv/related/v1/changes">>, 0]
    end,
    Patch = binary:encode_hex(crypto:hash(sha256,
        [Intent, term_to_binary(Changes, [deterministic])]), lowercase),
    case prior(StoredId, Key, Live) of
        #{<<"key">> := Key, <<"version">> := Base, <<"actor">> := Actor, <<"patch">> := Patch} = Saved
                when HasEdit orelse V =:= Base ->
            {receipt(Saved#{<<"id">> := Id}), replay};
        none ->
            {Current, Previous} = row(Key, Live),
            case related_base(Ops, Key, V, Current, Previous, Live) of
                conflict -> {#{<<"error">> => <<"conflict">>, <<"version">> => Current}, conflict};
                ok ->
                    Next = lists:foldl(fun related_apply/2, Previous, Ops),
                    Command = #{<<"key">> => Key, <<"id">> => Id, <<"version">> => Current, <<"value">> => Next},
                    Bound = Command#{<<"id">> := StoredId, <<"actor">> => Actor, <<"patch">> => Patch},
                    gate_commit(Command, Bound, Previous, Live)
            end;
        _ -> throw(aiv_denied)
    end.

related_op(#{<<"collection">> := Name, <<"put">> := #{<<"id">> := Id} = Row} = Op)
        when map_size(Op) =:= 2 -> {Name, Id, Row};
related_op(#{<<"collection">> := Name, <<"remove">> := Id} = Op)
        when map_size(Op) =:= 2 -> {Name, Id, remove};
related_op(#{<<"collection">> := Name, <<"edit">> := Id, <<"set">> := Fields} = Op)
        when map_size(Op) =:= 3, map_size(Fields) > 0, not is_map_key(<<"id">>, Fields) ->
    gate_require(map_size(web_rooms()) > 0),
    {Name, Id, {edit, Fields}};
related_op(_) -> throw(aiv_denied).

%% Only partial edits can move forward. The same request and root locks
%% acquired by prior/3 cover the history check, the new vote and the write.
related_base(Ops, Key, V, Current, Previous, Live) ->
    case lists:all(fun({_, _, Op}) -> is_tuple(Op) end, Ops) of
        false -> gate_require(V =:= Current);
        true ->
            gate_require(Current > 0),
            case V =< Current andalso Current - V =< web_edit_window() of
                false -> conflict;
                true ->
                    Fields = related_fields(Ops, Previous),
                    case Fields =/= missing andalso
                         related_history(Key, V, Current, Ops, Fields, Live) of
                        true -> ok;
                        false -> conflict
                    end
            end
    end.

related_fields(Ops, Value) ->
    try
        [case [Row || #{<<"id">> := K} = Row <- maps:get(Name, Value), K =:= Id] of
            [Item] ->
                Part = maps:with(maps:keys(Fields), Item),
                gate_require(map_size(Part) =:= map_size(Fields)),
                Part;
            [] -> throw(missing_item)
        end || {Name, Id, {edit, Fields}} <- Ops]
    catch throw:missing_item -> missing end.

%% Check every intervening revision, including a change that was later
%% undone, and detect deletion followed by reuse of the same item ID.
%% Authenticate one frame at a time instead of loading 16 MiB per writer.
related_history(_, Current, Current, _, _, _) -> true;
related_history(Key, V, Current, Ops, Fields, Live) ->
    Fields =:= related_fields(Ops, related_revision(Key, V, Live)) andalso
        related_history(Key, V + 1, Current, Ops, Fields, Live).

related_revision(Key, V, {postgres, Conn, {Schema, Seal}}) ->
    Entity = seal_index(Seal, <<"entity">>, Key),
    #{rows := [Frame]} = pg_cached(Conn, <<"aiv_edit_revision">>, <<
        "SELECT request_id,entity_key,revision,frame FROM ", Schema/binary,
        ".ledger WHERE entity_key=$1 AND revision=$2"
    >>, [Entity, V]),
    {Command, _} = pg_auth_frame(Seal, Frame),
    {V, AtVersion} = pg_value(Key, Command),
    AtVersion.

%% Replacing an item preserves the application's list order. New items
%% append in request order. Only page reads sort by ID.
related_apply({Name, Id, Action}, Value) ->
    Rows = maps:get(Name, Value),
    {Before, From} = lists:splitwith(fun(Row) -> maps:get(<<"id">>, Row) =/= Id end, Rows),
    Next = case {Action, From} of
        {{edit, _}, []} -> throw(aiv_denied);
        {{edit, Fields}, [Old | Rest]} -> [maps:merge(Old, Fields) | Rest];
        {remove, []} -> throw(aiv_denied);
        {remove, [_ | Rest]} -> Rest;
        {Row, []} -> [Row];
        {Row, [_ | Rest]} -> [Row | Rest]
    end,
    Value#{Name := Before ++ Next}.
-else.
related_route(_, _) -> missing.
related_item(_, _, _, _) -> missing.
related_read(_, _, _, _, _) -> throw(aiv_denied).
related_changes(_, _, _, _, _) -> throw(aiv_denied).
related_validate(_, Spec) when map_size(Spec) =:= 0 -> ok.
-endif.
