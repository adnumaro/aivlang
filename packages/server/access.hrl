%% The enclosing transaction owns the read, vote, write and final check.
%% Credentials never become part of a vote, seal, SQL query or diagnostic.
-ifdef(AIV_RECORD_HOST).
-define(CHECK_ROOT(Key), rec_root(Key)).
-define(CHECK_CAPACITY(Cmd,Live), rec_parent(Cmd, Live)).
-define(ACTION(Payload), rec_input(Payload)).
-define(SET_CLOCK(), rec_set_clock()).
-define(ROOT_ID(Actor,Id), rec_key({request,Actor,Id})).
-else.
-define(CHECK_ROOT(Key), ok).
-define(CHECK_CAPACITY(Cmd,Live), ok).
-define(ACTION(Payload), gate_action(Payload)).
-define(SET_CLOCK(), ok).
-define(ROOT_ID(Actor,Id), gate_request(Actor,Id)).
-endif.

gate_source() ->
    Path = os:getenv("AIV_IDENTITY_FILE"),
    true = os:unsetenv("AIV_IDENTITY_FILE"),
    absolute = filename:pathtype(Path),
    {Path, effective_uid()}.

gate_start({postgres,_,{<<"aiv_tx_",Ns/binary>>,_}}=Db) -> gate_start(Ns,Db);
gate_start({shards,Ns,_}=Db) -> gate_start(Ns,Db).

gate_start(Ns,Db) ->
    ok = ?SET_CLOCK(),
    Source = gate_source(),
    _ = gate_directory(Source,Ns),
    {guarded,Source,Ns,Db}.

%% The operator validates every record before activating the exact bytes.
%% Only the commitment crosses the private pipe to the deployment process.
gate_check(Name) ->
    process_flag(sensitive,true),
    try
        {Fingerprint,_,Records} = gate_directory(gate_source(),list_to_binary(Name)),
        gate_validate(Records),
        io:put_chars(Fingerprint)
    catch _:_ -> halt(1) end.

gate_directory(Source,Ns) ->
    {Policy,_,_,_} = gate_policy(),
    Bytes = snapshot(Source),
    #{<<"namespace">> := Ns, <<"policy">> := Policy} = Map = decode(Bytes),
    4 = map_size(Map),
    {Tokens,Records} = gate_bindings(Map),
    {binary:encode_hex(crypto:hash(sha256,Bytes),lowercase),Tokens,Records}.

gate_validate({owners,_}) -> ok; %% Fully validated by owned_directory.
gate_validate(Records) ->
    maps:foreach(fun(Key,Grant) -> identifier(Key), ?CHECK_ROOT(Key), gate_grant(Grant) end,Records).

gate_records(#{<<"tokens">> := Tokens, <<"records">> := Records}) ->
    true = is_map(Records),
    maps:foreach(fun(Digest,Person) -> hex(Digest),identifier(Person) end,Tokens),
    {Tokens,Records}.

gate_grant(Grant) ->
    #{<<"owner">> := Owner, <<"members">> := Members, <<"editors">> := Editors,
      <<"revision">> := Revision, <<"approvals">> := Reviews} = Grant,
    5 = map_size(Grant),
    identifier(Owner),
    true = is_integer(Revision) andalso Revision >= 0,
    [begin true = is_list(Group), lists:foreach(fun identifier/1,Group) end
        || Group <- [Members,Editors,Reviews]],
    {Owner,Members,Editors}.

%% Only an explicit policy decision may produce a denial in private traces.
%% Runtime failures still receive the same opaque response on the wire.
gate_require(true) -> ok;
gate_require(false) -> throw(aiv_denied).

gate_lookup(Key,Map) ->
    case maps:find(Key,Map) of
        {ok,Value} -> Value;
        error -> throw(aiv_denied)
    end.

gate_actor({_,Tokens,Records},Ns,Digest,Key) ->
    Actor = gate_lookup(Digest,Tokens),
    Grant = gate_lookup(Key,Records),
    Role = gate_role(Actor,Grant),
    gate_require(Role =/= denied),
    {gate_ref(Ns,Key,Actor),Role,Grant}.

%% Record reads and collection membership use exactly the same grants.
gate_role(Actor,Grant) ->
    {Owner,Members,Editors} = gate_grant(Grant),
    case {Actor =:= Owner, lists:member(Actor,Editors), lists:member(Actor,Members)} of
        {true,_,_} -> owner;
        {_,true,_} -> editor;
        {_,_,true} -> member;
        _ -> denied
    end.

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
    %% Keep older frames readable. Only the protected publication path
    %% can attach this intent. Never accept it on the application wire.
    Command = case maps:take(<<"publication">>,Stored) of
        error -> Stored;
        {Field,Rest} when is_binary(Field) ->
            #{<<"value">> := #{Field := <<"Published">>}} = Rest,
            Rest
    end,
    {write,_} = validate_write(gate_unpatch(maps:remove(<<"actor">>,Command))),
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
        {_,Field,_,_} ->
            case maps:find(Field,Value) of
                {ok,<<"Draft">>} -> ok;
                {ok,<<"Published">>} -> throw(aiv_denied);
                _ -> throw(aiv_invalid)
            end
    end;
gate_writer(_,_) -> throw(aiv_denied).

gate_draft(#{<<"version">> := V},Previous) ->
    case gate_policy() of
        {_,<<>>,_,_} -> ok;
        {_,Field,_,_} ->
            gate_require(V =:= 0 orelse maps:get(Field,Previous) =:= <<"Draft">>)
    end.

%% Ownership may have changed since this exact revision was written.
%% Neither the live owner nor the original author supplies a review.
gate_reviews(Grant,Ns,Key,V,Minimum,Author) ->
    #{<<"owner">> := Owner, <<"editors">> := Editors, <<"revision">> := Revision,
      <<"approvals">> := Reviews} = Grant,
    gate_require(Revision =:= V),
    Active = sets:intersection(sets:from_list(Reviews),sets:from_list(Editors)),
    Independent = sets:filter(fun(Person) ->
        Person =/= Owner andalso gate_ref(Ns,Key,Person) =/= Author
    end,Active),
    gate_require(sets:size(Independent) >= Minimum).

gate_vote(Command,Previous) ->
    case vote(Command,Previous) of
        commit -> ok;
        invalid_record -> throw(aiv_invalid);
        {reject,_} -> throw(aiv_rejected);
        failed -> error(vote_failed)
    end.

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
%% Unmarked history is readable, but does not prove a publish intent. A
%% previous owner-only policy could have written exactly the same payload.
gate_publish({Publisher,editor,Grant},Ns,Key,Id,V,{postgres,Conn,Storage}=Live) ->
    {_,Field,Minimum,_} = gate_policy(),
    gate_require(Field =/= <<>>),
    case prior(Id,Key,Live) of
        #{<<"key">> := Key, <<"version">> := V, <<"actor">> := Publisher, <<"publication">> := Field,
          <<"value">> := #{Field := <<"Published">>}} = Saved ->
            {receipt(Saved),replay};
        none ->
            %% pg_prior locked the request and document. Open the author
            %% and the value from one authenticated version of that row.
            Draft = pg_current_command(Conn,Storage,Key),
            {Current,Previous} = pg_value(Key,Draft),
            gate_require(V =:= Current andalso maps:get(Field,Previous) =:= <<"Draft">>),
            #{<<"actor">> := Author} = Draft,
            gate_require(Publisher =/= Author),
            ok = gate_reviews(Grant,Ns,Key,V,Minimum,Author),
            Next = Previous#{Field := <<"Published">>},
            Command = #{<<"id">> => Id, <<"key">> => Key, <<"version">> => V, <<"value">> => Next},
            ok = gate_vote(Command,Previous),
            _ = gate_persist(Command#{<<"actor">> => Publisher, <<"publication">> => Field},Live),
            {receipt(Command),commit};
        _ -> throw(aiv_denied)
    end;
gate_publish(_,_,_,_,_,_) -> throw(aiv_denied).

gate_packet({http,<<"Bearer ",Token/binary>>,Bytes}) -> {Token,Bytes};
gate_packet(<<Token:64/binary," ",Bytes/binary>>) -> {Token,Bytes}.

gate_input(Input) ->
    try
        {Token,Payload} = gate_packet(Input),
        hex(Token),
        {Token,?ACTION(Payload)}
    catch error:_ -> throw(aiv_invalid) end.

%% Select both the directory grammar and every operation from the same
%% compiled mode. Only the HTTP router can supply a collection tuple.
-ifdef(AIV_WEB).
gate_unpatch(#{<<"patch">> := Hash} = Stored) ->
    true = map_size(web_collections()) > 0,
    hex(Hash),
    maps:remove(<<"patch">>, Stored);
gate_unpatch(Stored) -> Stored.

gate_integrity(#{<<"value">> := Value}) -> related_validate(Value, web_collections()).
gate_emit(Command, Previous, Live) -> live_commit(Command, Previous, Live).

%% Shared projects have independent actors issuing both replacements and
%% batches. Keep pre-existing services on their original request namespace.
gate_request(Actor, Id) ->
    case map_size(web_collections()) of
        0 -> Id;
        _ -> binary:encode_hex(crypto:hash(sha256,
                 [<<"aiv/related/v1/request">>, 0, Actor, 0, Id]), lowercase)
    end.

gate_bindings(Map) ->
    case web_owned() of
        0 -> gate_records(Map);
        _ -> owned_directory(Map)
    end.

gate_action(Payload) ->
    case web_owned() of
        0 -> gate_web_action(Payload);
        Quota -> owned_action(Payload,Quota)
    end.

gate_web_action({collection,After,Limit}) ->
    true = web_collection(),
    {{collection,Limit},fun(Directory,_Ns,Digest,Live) ->
        web_page(Directory,Digest,After,Limit,Live)
    end};
gate_web_action({changes,Key,Id,_,_}=Intent) ->
    0 = map_size(web_documents()),
    fun(Directory,Ns,Digest,Live) ->
        {Actor,Role,_} = gate_actor(Directory,Ns,Digest,Key),
        related_changes(Intent,Actor,Role,gate_request(Actor,Id),Live)
    end;
gate_web_action({presence,Key,Name,Id,Action}) ->
    {Key,fun(Directory,Ns,Digest,Live) ->
        {Actor,Role,_} = gate_actor(Directory,Ns,Digest,Key),
        live_action(Key,Name,Id,Action,Actor,Role,Live)
    end};
gate_web_action({document,Key,Root,Operation}) ->
    {Key,fun(Directory,Ns,Digest,Live) ->
        {Actor,Role,_} = gate_actor(Directory,Ns,Digest,Key),
        doc_action(Key,Root,Operation,Actor,Role,Live)
    end};
gate_web_action(Bytes) ->
    case map_size(web_documents()) of
        0 -> gate_record(Bytes);
        _ -> doc_project(Bytes)
    end.
-else.
gate_unpatch(Stored) -> Stored.
gate_integrity(_) -> ok.
gate_emit(_,_,_) -> ok.
gate_request(_,Id) -> Id.
gate_bindings(Map) -> gate_records(Map).
gate_action(Bytes) -> gate_record(Bytes).
-endif.

gate_record(Bytes) ->
    Parsed = gate_parse(Bytes),
    Key = case Parsed of
        {read,K} -> K;
        {publish,K,_,_} -> K;
        {write,#{<<"key">> := K}} -> K
    end,
    fun(Directory,Ns,Digest,Live) ->
        ?CHECK_ROOT(Key),
        {Actor,Role,_} = Scope = gate_actor(Directory,Ns,Digest,Key),
        case Parsed of
            {read,_} ->
                {V,Stored} = row(Key,Live),
                {#{<<"key">> => Key, <<"version">> => V,
                   <<"value">> => gate_read(Role,Stored)},read};
            {publish,Key,Id,Revision} -> gate_publish(Scope,Ns,Key,Id,Revision,Live);
            {write,#{<<"id">> := Id} = Command} ->
                Bound = Command#{<<"actor">> => Actor, <<"id">> := ?ROOT_ID(Actor,Id)},
                gate_write(Role,Command,Bound,Live)
        end
    end.

%% The caller sees its original request ID. Storage additionally binds
%% authorship and, for private collections, a subject-scoped request ID.
gate_write(Role,Command,Bound,Live) ->
    gate_writer(Role,Command),
    case check(Bound,Live) of
        replay -> {receipt(Command),replay};
        {new,Previous} ->
            ok = gate_draft(Command,Previous),
            gate_commit(Command,Bound,Previous,Live);
        stale -> throw(aiv_denied);
        conflict -> throw(aiv_denied)
    end.

gate_commit(Command,Bound,Previous,Live) ->
    ?CHECK_CAPACITY(Command,Live),
    ok = gate_integrity(Command),
    ok = gate_vote(Command,Previous),
    _ = gate_persist(Bound,Live),
    ok = gate_emit(Command,Previous,Live),
    {receipt(Command),commit}.

gate_transact(Input, State) ->
    try
        {Token,Action} = gate_input(Input),
        Digest = binary:encode_hex(crypto:hash(sha256,Token),lowercase),
        {Result,Outcome} = gate_authorized(Digest, Action, State),
        Status = case Outcome of conflict -> 409; capacity -> 503; missing -> 404; _ -> 200 end,
        {Status,Result,State,Outcome}
    catch
        throw:aiv_invalid -> gate_refusal(State,invalid);
        throw:aiv_denied -> gate_refusal(State,denied);
        throw:aiv_rejected -> gate_refusal(State,reject);
        throw:aiv_stale_directory -> gate_refusal(State,stale_directory);
        _:_ -> gate_refusal(State,unavailable)
    end.

gate_authorized(Digest, Intent, {guarded,Source,Ns,Db}) ->
    Directory = gate_directory(Source,Ns),
    gate_route(Intent,{Source,Ns,Digest,Directory},Db).

-ifndef(AIV_SHARDS).
gate_route({_,Action},Context,Db) -> gate_transaction(Action,Context,Db);
gate_route(Action,Context,Db) -> gate_transaction(Action,Context,Db).
-endif.

gate_transaction(Action, {Source,Ns,Digest,Directory}, {postgres,Pool,Storage}) ->
    {Fingerprint,_,_} = Directory,
    {ok,Result} = 'Elixir.Postgrex':transaction(Pool,fun(Conn) ->
        {ok,Epoch} = pg_authorize(Conn,Storage,Fingerprint),
        {Schema,Seal} = Storage,
        Active = {Schema,Seal#{grant_epoch => Epoch}},
        Answer = Action(Directory,Ns,Digest,{postgres,Conn,Active}),
        %% Re-read authorization *inside* the database transaction.
        %% A stale grant rolls back even an INSERT that has completed.
        case gate_directory(Source,Ns) of
            {Fingerprint,_,_} -> ok;
            _ -> throw(aiv_stale_directory)
        end,
        Answer
    end,[{timeout,5000}]),
    Result.

gate_refusal(State,Outcome) -> {403,#{<<"error">> => <<"denied">>},State,Outcome}.
