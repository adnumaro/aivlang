%% The enclosing transaction owns the read, vote, write and final check.
%% Credentials never become part of a vote, seal, SQL query or diagnostic.
gate_start({postgres,_,{<<"aiv_tx_",Ns/binary>>,_}}=Db) ->
    Path = os:getenv("AIV_IDENTITY_FILE"),
    true = os:unsetenv("AIV_IDENTITY_FILE"),
    absolute = filename:pathtype(Path),
    Source = {Path, effective_uid()},
    _ = gate_directory(Source,Ns),
    {guarded,Source,Ns,Db}.

gate_directory(Source,Ns) ->
    {Policy,_,_,_} = gate_policy(),
    #{<<"namespace">> := Ns, <<"policy">> := Policy,
      <<"tokens">> := Tokens, <<"records">> := Records} = Map = decode(snapshot(Source)),
    4 = map_size(Map),
    true = is_map(Records),
    maps:foreach(fun(Digest,Person) -> hex(Digest),identifier(Person) end,Tokens),
    {Tokens,Records}.

gate_actor(Source,Ns,Digest,Key) ->
    {Tokens,Records} = gate_directory(Source,Ns),
    Actor = maps:get(Digest,Tokens),
    #{<<"owner">> := Owner, <<"members">> := Members, <<"editors">> := Editors,
      <<"revision">> := Revision, <<"approvals">> := Reviews} = Grant = maps:get(Key,Records),
    5 = map_size(Grant),
    identifier(Owner),
    true = is_integer(Revision) andalso Revision >= 0,
    [begin true = is_list(Group), lists:foreach(fun identifier/1,Group) end
        || Group <- [Members,Editors,Reviews]],
    Editor = lists:member(Actor,Editors),
    Role = case Actor of
        Owner -> owner;
        _ when Editor -> editor;
        _ -> true = lists:member(Actor,Members), member
    end,
    {gate_ref(Ns,Key,Actor),Role,Grant}.

%% The directory supplies a stable, non-reassignable local subject. Scope
%% references to one document. Keep them inside the authenticated frame,
%% independent of the current credential, encryption key and review policy.
gate_ref(Ns,Key,Actor) ->
    binary:encode_hex(crypto:hash(sha256,[<<"aiv/access/2/actor">>,0,Ns,0,Key,0,Actor]),lowercase).

%% Only open_frame may decode this storage representation. The wire parser
%% and the vote continue to accept exactly the four application fields.
gate_stored(Bytes) ->
    #{<<"actor">> := Actor} = Stored = decode(Bytes),
    hex(Actor),
    {write,_} = validate_write(maps:remove(<<"actor">>,Stored)),
    {write,Stored}.

gate_persist(Stored,Live) ->
    Bytes = iolist_to_binary(json:encode(Stored)),
    true = byte_size(Bytes) =< ?MAX_FRAME,
    persist(Bytes,Stored,Live).

gate_read(owner,Value) -> Value;
gate_read(Role,Value) ->
    {_,_,_,Fields} = gate_policy(),
    maps:filter(fun(K,_) ->
        Label = maps:get(K,Fields),
        Label =:= member orelse (Role =:= editor andalso Label =:= editor)
    end,Value).

gate_writer(owner,#{<<"value">> := Value}) ->
    case gate_policy() of
        {_,<<>>,_,_} -> ok;
        {_,Field,_,_} -> <<"Draft">> = maps:get(Field,Value)
    end.

gate_draft(#{<<"version">> := V},Previous) ->
    case gate_policy() of
        {_,<<>>,_,_} -> ok;
        {_,Field,_,_} ->
            true = V =:= 0 orelse maps:get(Field,Previous) =:= <<"Draft">>,
            ok
    end.

%% Ownership may have changed since this exact revision was written.
%% Neither the live owner nor the original author supplies a review.
gate_reviews(Grant,Ns,Key,V,Minimum,Author) ->
    #{<<"owner">> := Owner, <<"editors">> := Editors, <<"revision">> := V,
      <<"approvals">> := Reviews} = Grant,
    Active = sets:intersection(sets:from_list(Reviews),sets:from_list(Editors)),
    Independent = sets:filter(fun(Person) ->
        Person =/= Owner andalso gate_ref(Ns,Key,Person) =/= Author
    end,Active),
    true = sets:size(Independent) >= Minimum,
    ok.

%% Publication is a typed intent. The caller never resubmits hidden fields.
gate_parse(Bytes) when byte_size(Bytes) =< ?MAX_FRAME ->
    case parse(Bytes) of
        invalid ->
            #{<<"publish">> := true, <<"key">> := Key, <<"id">> := Id,
              <<"version">> := V} = Map = decode(Bytes),
            4 = map_size(Map),
            identifier(Key), identifier(Id),
            true = is_integer(V) andalso V > 0 andalso V < 9223372036854775807,
            {publish,Key,Id,V};
        Parsed -> Parsed
    end.

%% An authorized retry by the same subject precedes the new quorum check.
gate_publish({Publisher,editor,Grant},Ns,Key,Id,V,{postgres,Conn,Storage}=Live) ->
    {_,Field,Minimum,_} = gate_policy(),
    true = Field =/= <<>>,
    case prior(Id,Key,Live) of
        #{<<"key">> := Key, <<"version">> := V, <<"actor">> := Publisher,
          <<"value">> := #{Field := <<"Published">>}} = Saved ->
            {receipt(Saved),replay};
        none ->
            %% pg_prior locked the request and document. Open the author
            %% and the value from one authenticated version of that row.
            #{<<"actor">> := Author} = Draft = pg_current_command(Conn,Storage,Key),
            {V,Previous} = pg_value(Key,Draft),
            <<"Draft">> = maps:get(Field,Previous),
            true = Publisher =/= Author,
            ok = gate_reviews(Grant,Ns,Key,V,Minimum,Author),
            Next = Previous#{Field := <<"Published">>},
            Command = #{<<"id">> => Id, <<"key">> => Key, <<"version">> => V, <<"value">> => Next},
            commit = vote(Command,Previous),
            _ = gate_persist(Command#{<<"actor">> => Publisher},Live),
            {receipt(Command),commit}
    end.

gate_packet({http,<<"Bearer ",Token/binary>>,Bytes}) -> {Token,Bytes};
gate_packet(<<Token:64/binary," ",Bytes/binary>>) -> {Token,Bytes}.

gate_transact(Input, {guarded,Source,Ns,{postgres,Pool,Storage}}=State) ->
    try
        {Token,Bytes} = gate_packet(Input),
        hex(Token),
        Digest = binary:encode_hex(crypto:hash(sha256,Token),lowercase),
        Parsed = gate_parse(Bytes),
        Key = case Parsed of
            {read,K} -> K;
            {publish,K,_,_} -> K;
            {write,#{<<"key">> := K}} -> K
        end,
        {Actor,Role,_} = Scope = gate_actor(Source,Ns,Digest,Key),
        {ok,{Result,Outcome}} = 'Elixir.Postgrex':transaction(Pool,fun(Conn) ->
            pg_authorize(Conn,Storage),
            Live = {postgres,Conn,Storage},
            Answer = case Parsed of
                {read,_} ->
                    {V,Stored} = row(Key,Live),
                    {#{<<"key">> => Key, <<"version">> => V,
                       <<"value">> => gate_read(Role,Stored)},read};
                {publish,Key,Id,Revision} -> gate_publish(Scope,Ns,Key,Id,Revision,Live);
                {write,Command} ->
                    gate_writer(Role,Command),
                    Bound = Command#{<<"actor">> => Actor},
                    case check(Bound,Live) of
                        replay -> {receipt(Command),replay};
                        {new,Previous} ->
                            ok = gate_draft(Command,Previous),
                            commit = vote(Command,Previous),
                            _ = gate_persist(Bound,Live),
                            {receipt(Command),commit};
                        _ -> error(denied)
                    end
            end,
            %% Re-read authorization *inside* the database transaction.
            %% A stale grant rolls back even an INSERT that has completed.
            Scope = gate_actor(Source,Ns,Digest,Key),
            Answer
        end,[{timeout,5000}]),
        {200,Result,State,Outcome}
    catch _:_ -> {403,#{<<"error">> => <<"denied">>},State,denied} end.
