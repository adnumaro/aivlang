%% A separate, operator-provisioned directory grammar. A subject may have
%% multiple credentials, but a token alone never provisions an owner.
owned_directory(#{<<"tokens">> := Tokens, <<"owners">> := Owners}) ->
    maps:foreach(fun(Digest,Subject) -> hex(Digest), hex(Subject) end, Tokens),
    lists:foreach(fun hex/1, Owners),
    Set = sets:from_list(Owners),
    true = sets:size(Set) =:= length(Owners),
    {Tokens,{owners,Set}}.

%% Only the exact HTTP collection route can construct a create intent.
%% Pipe commands and keyed PUTs always go through the update-only path.
owned_action({seen,Key}, Quota) ->
    fun({_,Tokens,{owners,Set}}, Ns, Digest, Live) ->
        Subject = maps:get(Digest, Tokens, none),
        Own = sets:is_element(Subject, Set) andalso lists:member(Key, element(4, owned_scope(Ns, Subject, Quota))),
        gate_seen(Key, case Own of true -> owner; false -> denied end, fun() -> gate_row(Key, Live) end)
    end;
owned_action({view,Key}, Quota) ->
    Seen = owned_action({seen,Key}, Quota),
    fun({_,Tokens,_}=Directory, Ns, Digest, Live) ->
        gate_require(Digest =:= none orelse is_map_key(Digest,Tokens)),
        gate_viewed(Seen(Directory, Ns, Digest, Live))
    end;
owned_action(Payload, Quota) ->
    Intent = case Payload of
        {create,_,_} -> Payload;
        {collection,_,_} -> Payload;
        {shown,_,_} -> Payload;
        {may,_} -> Payload;
        {change,_,_,_,_} -> Payload;
        {changes,_,_,_,_} -> Payload;
        Bytes -> parse(Bytes)
    end,
    fun({_,Tokens,{owners,Set}}, Ns, Digest, Live) ->
        Subject = gate_lookup(Digest, Tokens),
        gate_require(sets:is_element(Subject, Set)),
        owned_apply(Intent, owned_scope(Ns, Subject, Quota), Live)
    end.

owned_scope(Ns, Subject, Quota) ->
    Prefix = owned_hash(<<"keys">>, Ns, Subject, <<>>),
    {Ns,Subject,Prefix,[<<Prefix/binary, $., ($0 + I div 10), ($0 + I rem 10)>>
                        || I <- lists:seq(1, Quota)]}.

%% Opaque, permanent subjects are independent of bearer and seal rotations.
%% Both inputs after the domain separator are validated identifiers.
owned_hash(Label, Ns, Subject, Suffix) ->
    binary:encode_hex(crypto:hash(sha256,
        [<<"aiv/owned/v1/">>,Label,0,Ns,0,Subject,0,Suffix]), lowercase).

owned_ref(Ns, Key, Subject, {postgres,_,{_,Seal}}) -> gate_ref(Seal, Ns, Key, Subject).

owned_apply({collection,After,Limit}, {_,_,_,Keys}, Live) ->
    web_page_keys([K || K <- Keys, K > After], Limit, Live);
owned_apply({shown,After,Limit}, {_,_,_,Keys}, Live) ->
    {#{<<"items">> := Items} = Page, read} =
        web_page_keys([{K, owner} || K <- Keys, K > After], Limit, fun doc_project_key/1, Live, values),
    {Page#{<<"items">> := [gate_shown(owner, Item) || Item <- Items]}, read};
%% Whoever comes here may create records. How many is no right, and the refusal says it.
owned_apply({may,create}, _, _) -> {#{},read};
owned_apply({read,Key}, {_,_,_,Keys}, Live) ->
    gate_require(lists:member(Key, Keys)),
    {Version,Value} = row(Key, Live),
    {#{<<"key">> => Key, <<"version">> => Version, <<"value">> => Value},read};
owned_apply({changes,Key,Id,_,_}=Intent, {Ns,Subject,_,Keys}, Live) ->
    gate_require(lists:member(Key, Keys)),
    related_changes(Intent, owned_ref(Ns, Key, Subject, Live), owner,
                    owned_hash(<<"request">>, Ns, Subject, Id), Live);
owned_apply({change,Key,Id,V,Fields}, {Ns,Subject,_,Keys}, Live) ->
    gate_require(lists:member(Key, Keys)),
    gate_change(owner, #{<<"id">> => Id,<<"key">> => Key,<<"version">> => V}, Fields,
                #{<<"actor">> => owned_ref(Ns, Key, Subject, Live),
                  <<"id">> => owned_hash(<<"request">>, Ns, Subject, Id)}, Live);
owned_apply({write,#{<<"key">> := Key, <<"version">> := V, <<"id">> := Id} = Command},
            {Ns,Subject,_,Keys}, Live) ->
    gate_require(V > 0 andalso lists:member(Key, Keys)),
    Bound = Command#{<<"id">> := owned_hash(<<"request">>, Ns, Subject, Id),
                      <<"actor">> => owned_ref(Ns, Key, Subject, Live)},
    gate_write(owner, Command, Bound, Live);
owned_apply({create,Id,Value}, {Ns,Subject,Prefix,Keys}, Live) ->
    Request = owned_hash(<<"request">>, Ns, Subject, Id),
    %% pg_prior locks the scoped request and then this owner's allocation
    %% space through commit. The bare prefix is never a valid record key.
    %% After waiting, read the receipt in a fresh READ COMMITTED statement.
    Saved = prior(Request, Prefix, Live),
    Key = case Saved of
        none -> owned_free(Keys, Live);
        #{<<"key">> := Existing} ->
            gate_require(lists:member(Existing, Keys)),
            Existing
    end,
    Command = #{<<"key">> => Key, <<"id">> => Id, <<"version">> => 0, <<"value">> => Value},
    Bound = Command#{<<"id">> := Request, <<"actor">> => owned_ref(Ns, Key, Subject, Live)},
    case Saved of
        none -> gate_commit(owner, Command, Bound, {0,#{},[0,0,0,0]}, Live);
        Bound -> {receipt(Command),replay};
        _ -> throw(aiv_sent)
    end;
owned_apply(_, _, _) -> throw(aiv_invalid).

%% Never infer ownership from a stored row. Probe only the preauthorized
%% slots, with no plaintext key in SQL. A rejected vote consumes no slot.
owned_free(Keys, {postgres,Conn,{Schema,Seal}}) ->
    Indexes = [seal_index(Seal, <<"entity">>, Key) || Key <- Keys],
    case pg_cached(Conn, <<"aiv_owned_free">>, <<
        "SELECT g.ord FROM pg_catalog.unnest($1::bytea[]) WITH ORDINALITY AS g(entity,ord) "
        "WHERE NOT EXISTS (SELECT FROM ", Schema/binary, ".ledger WHERE entity_key=g.entity) "
        "ORDER BY g.ord LIMIT 1"
    >>, [Indexes]) of
        #{rows := [[Pos]]} -> lists:nth(Pos, Keys);
        #{rows := []} -> throw(aiv_denied)
    end.
