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

%% Only a service with several kinds of record gives an operation other records.
gate_told(_) -> ok.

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
%% Only the commitment and optional authority name cross the private pipe.
gate_check(Name) ->
    process_flag(sensitive,true),
    try
        {Fingerprint,_,Records} = gate_directory(gate_source(),list_to_binary(Name)),
        gate_validate(Records),
        case Fingerprint of
            {issuer,Id,_,Hash} -> io:put_chars([Hash,<<":">>,Id]);
            Hash -> io:put_chars(Hash)
        end
    catch _:_ -> halt(1) end.

%% A request asks twice, and the file seldom changes. Keep what it said while
%% its stamp is the same. A stamp counts whole seconds, so a file that changed
%% a moment ago can change again under the same one. Keep only a settled file.
gate_directory(Source,Ns) ->
    Stamp = snapshot_stamp(Source),
    Name = {Source,Ns,Stamp},
    case persistent_term:get(aiv_directory,none) of
        {Name,Directory} -> Directory;
        _ ->
            Now = erlang:system_time(second),
            Directory = gate_read_directory(Source,Ns,Stamp),
            case Stamp of
                #file_info{ctime=Changed} when Changed < Now-1 ->
                    persistent_term:put(aiv_directory,{Name,Directory});
                _ -> ok
            end,
            Directory
    end.

gate_read_directory(Source,Ns,Stamp) ->
    {Policy,_,_,_} = gate_policy(),
    Bytes = snapshot(Source,Stamp),
    #{<<"namespace">> := Ns, <<"policy">> := Policy} = Map = decode(Bytes),
    Hash = binary:encode_hex(crypto:hash(sha256,Bytes),lowercase),
    case Map of
        #{<<"issuer">> := Issuer} when map_size(Map) =:= 5 ->
            gate_issued(Hash,Issuer,Map);
        _ when map_size(Map) =:= 4 ->
            {Tokens,Records} = gate_bindings(Map),
            {Hash,Tokens,Records}
    end.

%% The publication profile has a single PostgreSQL primary. Keep local
%% directories, private collections and sharded routes on their own grammar.
-ifdef(AIV_SHARDS).
gate_issued(_,_,_) -> error(issuer).
-else.
gate_issued(Hash,Issuer,Map) when map_size(Issuer) =:= 3 ->
    {_,Field,_,_} = gate_policy(),
    true = Field =/= <<>>,
    #{<<"id">> := Id,<<"serial">> := Serial,<<"subjects">> := Subjects} = Issuer,
    true = is_integer(Serial) andalso Serial > 0 andalso Serial < 1 bsl 63,
    true = is_binary(Id),
    match = re:run(Id, <<"\\A[a-z][a-z0-9_]{0,40}\\z">>, [{capture,none}]),
    Unique = sets:from_list(maps:values(Subjects)),
    true = sets:size(Unique) =:= map_size(Subjects),
    Names = maps:map(fun(Subject,Person) ->
        [begin
             true = is_binary(S),
             match = re:run(S, <<"\\A[A-Za-z0-9_-]{1,64}\\z">>, [{capture,none}])
         end || S <- [Subject,Person]],
        <<Id/binary,":",Subject/binary>>
    end,Subjects),
    {Tokens,Records} = gate_records(Map),
    Bound = maps:map(fun(_,Subject) -> maps:get(Subject,Names) end,Tokens),
    Grants = maps:map(fun(_,Grant) ->
        maps:map(fun
            (<<"revision">>,Revision) -> Revision;
            (<<"owner">>,Owner) -> maps:get(Owner,Names);
            (_,List) -> [maps:get(S,Names) || S <- List]
        end,Grant)
    end,Records),
    {{issuer,Id,Serial,Hash},Bound,Grants}.
-endif.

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

gate_actor(Directory,Ns,Digest,Key,{postgres,_,{_,Seal}}) ->
    {Actor,Role,Grant} = gate_known(Directory,Digest,Key),
    {gate_ref(Seal,Ns,Key,Actor),Role,Grant}.

%% Who has a role on this record, before anybody asks a database.
gate_known({_,Tokens,Records},Digest,Key) ->
    Actor = gate_lookup(Digest,Tokens),
    Grant = gate_lookup(Key,Records),
    Role = gate_role(Actor,Grant),
    gate_require(Role =/= denied),
    {Actor,Role,Grant}.

%% Record reads and collection membership use exactly the same grants.
gate_role(Actor,Grant) ->
    {Owner,Members,Editors} = gate_grant(Grant),
    case {Actor =:= Owner, lists:member(Actor,Editors), lists:member(Actor,Members)} of
        {true,_,_} -> owner;
        {_,true,_} -> editor;
        {_,_,true} -> member;
        _ -> denied
    end.

%% People choose their request IDs without knowing those of anybody else. An
%% actor belongs to one record, so an ID only has to be new for that person there.
gate_request(Actor,Id) ->
    binary:encode_hex(crypto:hash(sha256,[<<"aiv/access/2/request">>,0,Actor,0,Id]),lowercase).

%% Only open_frame reads a stored command. The wire parser and the vote
%% continue to accept exactly the four application fields.
gate_stored(#{<<"actor">> := Actor} = Stored) ->
    match = hex(Actor),
    %% Keep older frames readable. Only the protected publication path
    %% can attach this intent. Never accept it on the application wire.
    Command = case maps:take(<<"publication">>,Stored) of
        error -> Stored;
        {Field,Rest} when is_binary(Field) ->
            #{<<"value">> := #{Field := <<"Published">>}} = Rest,
            Rest
    end,
    [_,_,_,_] = maps:get(<<"seen">>,Command,[0,0,0,0]),
    {write,_} = validate_write(gate_unasked(maps:without([<<"actor">>,<<"seen">>],Command))),
    ok.

%% The head of a version by itself, as a list opens it. One with another name comes from a later
%% program, and that can change what the rest means.
gate_headed(Head) ->
    [] = maps:keys(Head) -- [<<"actor">>,<<"asked">>,<<"id">>,<<"key">>,<<"publication">>,<<"seen">>,<<"version">>],
    Head.

%% How many versions a record has, the value of the last one and its counts (gate.hrl).
gate_row(Key,{postgres,Conn,Storage}) ->
    Command = pg_current_command(Conn,Storage,Key),
    {V,Value} = pg_value(Key,Command),
    {V,Value,gate_counts(Command)};
gate_row(Key,Live) ->
    {V,Value} = row(Key,Live),
    {V,Value,[V,V,V,V]}.

%% Only a service without lists inside a record has such counts, which the Kit says in
%% gate_counting/0. Where many people change parts of one record at once, and in what lies beside a
%% record, each version counts for everybody.
gate_counts(none) -> [0,0,0,0];
gate_counts(#{<<"seen">> := Seen}) -> gate_approving(Seen);
gate_counts(#{<<"version">> := V}) -> lists:duplicate(4,V+1).

%% Where editors approve what goes out, they have the number of the owner. So each change is one for
%% them, also one of a field that they do not read, or from a time when the forms asked for no
%% approvals, and an approval is for one version and no other.
gate_approving([Public,Member,_,Owner]=Seen) ->
    case gate_policy() of {_,<<>>,_,_} -> Seen; _ -> [Public,Member,Owner,Owner] end.

%% The next version with its counts, for the ledger.
gate_seen_by(#{<<"value">> := Next}=Stored,Previous,Seen) ->
    Gives = fun(Value) -> fun(Role) -> gate_gives(Role,Value) end end,
    Before = case Seen of [_,_,_,0] -> fun(_) -> none end; _ -> Gives(Previous) end,
    case gate_counting() of
        true -> Stored#{<<"seen">> => gate_approving(gate_counted(Seen,Before,Gives(Next)))};
        false -> Stored
    end.

%% What somebody with this role gets of a record, or none. Without a role that is what is public, and
%% nothing of a draft.
gate_gives(denied,Value) ->
    case gate_open() andalso gate_shows(Value) of true -> gate_read(public,Value); false -> none end;
gate_gives(Role,Value) -> gate_read(Role,Value).

gate_shows(Value) ->
    {_,Field,_,_} = gate_policy(),
    Field =:= <<>> orelse maps:get(Field,Value,none) =:= <<"Published">>.

%% Whether somebody who has not signed in reads a part of a record.
gate_open() ->
    {_,_,_,Fields} = gate_policy(),
    lists:member(public,maps:values(Fields)).

%% What whoever has sent a request gets for the version that it left.
gate_receipt(Role,#{<<"id">> := Id,<<"key">> := Key},Stored) ->
    #{<<"commit">> => true,<<"id">> => Id,<<"key">> => Key,<<"version">> => gate_number(Role,gate_counts(Stored))}.

%% Only the owner writes here. A write of the same value leaves their count unchanged.
%% The receipt stores the preceding physical revision. Its row gives the exact count
%% the owner had to send, even after later writes. Creation has no preceding row.
gate_left(#{<<"version">> := 0},Number,_) -> Number =:= 0;
gate_left(#{<<"seen">> := _,<<"key">> := Key,<<"version">> := V},Number,Live) ->
    Previous = pg_revision_command(Key,V,Live),
    Number =:= gate_number(owner,gate_counts(Previous));
gate_left(#{<<"version">> := V},Number,_) -> V =:= Number.

gate_read(owner,Value) -> Value;
gate_read(Role,Value) ->
    {_,_,_,Fields} = gate_policy(),
    maps:filter(fun(K,_) -> gate_reads(Role,maps:get(K,Fields)) end,Value).

gate_reads(_,public) -> true;
gate_reads(public,_) -> false;
gate_reads(Role,Label) -> Label =:= member orelse (Role =:= editor andalso Label =:= editor).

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
gate_reviews(Seal,Grant,Ns,Key,V,Minimum,Author) ->
    #{<<"owner">> := Owner, <<"editors">> := Editors, <<"revision">> := Revision,
      <<"approvals">> := Reviews} = Grant,
    gate_require(Revision =:= V),
    Active = sets:intersection(sets:from_list(Reviews),sets:from_list(Editors)),
    Independent = sets:filter(fun(Person) ->
        Person =/= Owner andalso gate_ref(Seal,Ns,Key,Person) =/= Author
    end,Active),
    gate_require(sets:size(Independent) >= Minimum).

gate_vote(Command,Previous) -> gate_voted(vote(Command,Previous)).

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
%% A route in JSON does not tell a changed record from a refusal. A form does.
gate_publish({Publisher,editor,_}=Scope,Ns,Key,Id,Number,Live) ->
    {_,Field,_,_} = gate_policy(),
    gate_require(Field =/= <<>>),
    StoredId = gate_request(Publisher,Id),
    Sent = #{<<"id">> => Id, <<"key">> => Key},
    case prior(StoredId,Key,Live) of
        #{<<"key">> := Key, <<"actor">> := Publisher, <<"publication">> := Field,
          <<"value">> := #{Field := <<"Published">>}} = Saved ->
            %% A publication is a change for each editor, so they sent the number before it.
            gate_again(gate_number(editor,gate_counts(Saved)) =:= Number+1),
            {gate_receipt(editor,Sent,Saved),replay};
        none ->
            {V,Previous,Seen} = gate_ready(Scope,Ns,Key,Number,Live),
            Command = Sent#{<<"version">> => V, <<"value">> => Previous#{Field := <<"Published">>}},
            ok = gate_vote(Command,Previous),
            Stored = gate_seen_by(Command#{<<"id">> := StoredId, <<"actor">> => Publisher, <<"publication">> => Field},Previous,Seen),
            _ = persist(Stored,Live),
            {gate_receipt(editor,Sent,Stored),commit};
        _ -> throw(aiv_sent)
    end;
gate_publish(_,_,_,_,_,_) -> throw(aiv_denied).

%% The last version of a draft that this person may publish now. To store the next one, pg_prior has
%% locked the request and the document before. The number is the one that editors have for it, because
%% they are the ones who approve and publish.
gate_ready({Publisher,editor,Grant},Ns,Key,Number,{postgres,Conn,{_,Seal}=Storage}) ->
    {_,Field,Minimum,_} = gate_policy(),
    %% Open the author and the value from one authenticated version of the row.
    Draft = pg_current_command(Conn,Storage,Key),
    {V,Previous} = pg_value(Key,Draft),
    Seen = gate_counts(Draft),
    gate_fresh(Number =:= gate_number(editor,Seen)),
    gate_require(maps:get(Field,Previous) =:= <<"Draft">>),
    #{<<"actor">> := Author} = Draft,
    gate_require(Publisher =/= Author),
    ok = gate_reviews(Seal,Grant,Ns,Key,Number,Minimum,Author),
    {V,Previous,Seen};
gate_ready(_,_,_,_,_) -> throw(aiv_denied).

%% Select both the directory grammar and every operation from the same
%% compiled mode. Only the HTTP router can supply a collection tuple.
-ifdef(AIV_WEB).
gate_unasked(#{<<"asked">> := Hash} = Stored) ->
    true = map_size(web_collections()) > 0,
    hex(Hash),
    maps:remove(<<"asked">>, Stored);
gate_unasked(Stored) -> Stored.

gate_integrity(#{<<"value">> := Value}) -> related_validate(Value, web_collections()).
gate_emit(Command, Previous, Live) -> live_commit(Command, Previous, Live).

gate_bindings(Map) ->
    case web_owned() of
        0 -> gate_records(Map);
        _ -> owned_directory(Map)
    end.

%% What a page asks for. It names the kind of the record, and here is only one.
record_action({get,_,[Key]}) -> gate_action({seen,Key});
record_action({list,_,none,After,Limit}) -> gate_action({shown,After,Limit});
record_action({change,_,Key,Id,V,Fields}) -> gate_action({change,Key,Id,V,Fields});
record_action({publish,_,Key,Id,V}) -> gate_action({publish,Key,Id,V});
record_action({create,_,Id,{value,Value}}) -> gate_action({create,Id,Value});
record_action({may,{create,_,none}}) -> gate_action({may,create});
record_action({may,What}) -> gate_action({may,What});
record_action({record_op,_,_} = Operation) -> ?ACTION(Operation).

record_writes(_,Role) -> Role =:= owner.
record_changes(_,_,_) -> true.
record_grows(_,_) -> false.
record_owns(_) -> false.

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
%% The acts of a page. No route in JSON makes these two.
gate_web_action({change,Key,Id,V,Fields}) ->
    %% The main record of a service with documents does not change.
    0 = map_size(web_documents()),
    fun(Directory,Ns,Digest,Live) ->
        ?CHECK_ROOT(Key),
        {Actor,Role,_} = gate_actor(Directory,Ns,Digest,Key,Live),
        gate_change(Role,#{<<"id">> => Id,<<"key">> => Key,<<"version">> => V},Fields,
                    #{<<"actor">> => Actor,<<"id">> => ?ROOT_ID(Actor,Id)},Live)
    end;
gate_web_action({publish,Key,Id,V}) ->
    0 = map_size(web_documents()),
    gate_command(Key,{publish,Key,Id,V});
%% Whether a page may offer an act to this person. Nothing is stored, and the act asks again.
gate_web_action({may,{publish,Key,V}}) ->
    fun(Directory,Ns,Digest,Live) ->
        ?CHECK_ROOT(Key),
        _ = gate_ready(gate_actor(Directory,Ns,Digest,Key,Live),Ns,Key,V,Live),
        {#{},read}
    end;
gate_web_action({may,{child,Key}}) ->
    fun(Directory,_Ns,Digest,_Live) ->
        ?CHECK_ROOT(Key),
        _ = gate_known(Directory,Digest,Key),
        {#{},read}
    end;
%% The same question from the address in JSON.
gate_web_action({view,Key}) ->
    Seen = gate_web_action({seen,Key}),
    {Key,fun(Directory,Ns,Digest,Live) -> gate_viewed(Seen(Directory,Ns,Digest,Live)) end};
%% A token that nobody has is refused, so whoever kept one hears what a visitor hears.
gate_web_action({seen,Key}) ->
    fun({_,Tokens,Records},_Ns,Digest,Live) ->
        ?CHECK_ROOT(Key),
        gate_require(Digest =:= none orelse is_map_key(Digest,Tokens)),
        %% Only the file of the operator says which records there are.
        Grant = gate_lookup(Key,Records),
        Role = case Tokens of
            #{Digest := Actor} -> gate_role(Actor,Grant);
            _ -> denied
        end,
        gate_seen(Key,Role,fun() -> gate_row(doc_project_key(Key),Live) end)
    end;
%% For a view, with the values that the person may read.
gate_web_action({shown,After,Limit}) ->
    true = web_collection(),
    fun(Directory,_Ns,Digest,Live) -> web_shown(Directory,Digest,After,Limit,Live) end;
gate_web_action({changes,Key,Id,_,_}=Intent) ->
    0 = map_size(web_documents()),
    fun(Directory,Ns,Digest,Live) ->
        {Actor,Role,_} = gate_actor(Directory,Ns,Digest,Key,Live),
        related_changes(Intent,Actor,Role,gate_request(Actor,Id),Live)
    end;
gate_web_action({presence,Key,Name,Id,Action}) ->
    {Key,fun(Directory,Ns,Digest,Live) ->
        {Actor,Role,_} = gate_actor(Directory,Ns,Digest,Key,Live),
        live_action(Key,Name,Id,Action,Actor,Role,Live)
    end};
gate_web_action({document,Key,Root,Operation}) ->
    {Key,fun(Directory,Ns,Digest,Live) ->
        {Actor,Role,_} = gate_actor(Directory,Ns,Digest,Key,Live),
        doc_action(Key,Root,Operation,Actor,Role,Live)
    end};
gate_web_action(Bytes) ->
    case map_size(web_documents()) of
        0 -> gate_record(Bytes);
        _ -> doc_project(Bytes)
    end.
%% Some fields of a record, over what is there now. The rights come first, then a repetition of
%% the same request, then the version that the person saw, and at the end the rule. The rule
%% gets the whole record, as from the route in JSON.
gate_change(Role,#{<<"key">> := Key,<<"version">> := Number}=Command,Fields,Mine,Live) ->
    gate_require(Role =:= owner),
    case prior(maps:get(<<"id">>,Mine),Key,Live) of
        none ->
            {_,Previous,Seen} = Last = gate_row(Key,Live),
            gate_fresh(Number =:= gate_number(Role,Seen)),
            Next = Command#{<<"value">> => maps:merge(Previous,Fields)},
            gate_writer(Role,Next),
            ok = gate_draft(Next,Previous),
            gate_commit(Role,Next,maps:merge(Next,Mine),Last,Live);
        Saved ->
            gate_again(gate_same(Saved,Key,Fields) andalso gate_left(Saved,Number,Live)),
            {gate_receipt(Role,Command,Saved),replay}
    end.

%% The stored command has the whole record as it was then, so only the fields of the act say
%% whether this is the same one.
gate_same(#{<<"key">> := Key,<<"value">> := Value},Key,Fields) -> maps:with(maps:keys(Fields),Value) =:= Fields;
gate_same(_,_,_) -> false.

%% One record for a view. Whoever has no role in it reads its public fields, and in a service
%% with publications only those of a published record. The JSON routes never come here.
gate_seen(Key,Role,Row) ->
    gate_require(Role =/= denied orelse gate_open()),
    {_,Value,Seen} = Row(),
    gate_require(Role =/= denied orelse gate_shows(Value)),
    {gate_shown(Role,#{<<"key">> => Key,<<"version">> => gate_number(Role,Seen),<<"value">> => Value}),read}.

%% A record as this person may read it, and what a form for it depends on: the role, and whether
%% it is no draft any more, which nobody changes. A view does not get these two.
gate_shown(Role,#{<<"value">> := Value}=Item) ->
    {_,Field,_,_} = gate_policy(),
    Reader = case Role of denied -> public; _ -> Role end,
    Item#{<<"value">> := gate_read(Reader,Value),<<"role">> => Role,
          <<"open">> => Field =:= <<>> orelse maps:get(Field,Value,none) =:= <<"Draft">>}.

%% Whoever has no role hears nothing of a record without a value.
gate_viewed({#{<<"role">> := Role,<<"version">> := Version}=Item,read}) ->
    gate_require(Role =/= denied orelse Version > 0),
    {maps:without([<<"role">>,<<"open">>],Item),read}.

gate_visits({view,_}) -> gate_open();
gate_visits(_) -> false.
-else.
gate_unasked(Stored) -> Stored.
gate_integrity(_) -> ok.
gate_emit(_,_,_) -> ok.
gate_bindings(Map) -> gate_records(Map).
gate_action(Bytes) -> gate_record(Bytes).
gate_visits(_) -> false.
-endif.

gate_record(Bytes) ->
    Parsed = gate_parse(Bytes),
    Key = case Parsed of
        {read,K} -> K;
        {publish,K,_,_} -> K;
        {write,#{<<"key">> := K}} -> K
    end,
    gate_command(Key,Parsed).

gate_command(Key,Parsed) ->
    fun(Directory,Ns,Digest,Live) ->
        ?CHECK_ROOT(Key),
        {Actor,Role,_} = Scope = gate_actor(Directory,Ns,Digest,Key,Live),
        case Parsed of
            {read,_} ->
                {_,Stored,Seen} = gate_row(Key,Live),
                {#{<<"key">> => Key, <<"version">> => gate_number(Role,Seen),
                   <<"value">> => gate_read(Role,Stored)},read};
            {publish,Key,Id,Revision} -> gate_publish(Scope,Ns,Key,Id,Revision,Live);
            {write,#{<<"id">> := Id} = Command} ->
                Bound = Command#{<<"actor">> => Actor, <<"id">> := ?ROOT_ID(Actor,Id)},
                gate_write(Role,Command,Bound,Live)
        end
    end.

%% With a queue, only the queue records what a provider answered. A person may
%% ask for a delivery, write the tags that the operator left to people, or
%% leave the tag alone. A record that already asks for one can only be taken
%% back. Any other change to it would be a second request.
-ifdef(AIV_ASKS).
gate_asks(#{<<"value">> := Value},Previous) ->
    {Field,[First|_] = Asked,People} = ?AIV_ASKS,
    #{Field := Next} = Value,
    Prior = maps:get(Field,Previous,none),
    Allowed = case lists:member(Prior,Asked) of
        true -> lists:member(Next,People -- Asked);
        false -> Next =:= Prior orelse lists:member(Next,[First|People])
    end,
    case Allowed of true -> ok; false -> throw(aiv_rejected) end.
-else.
gate_asks(_,_) -> ok.
-endif.

%% The caller sees its original request ID. Storage additionally binds
%% authorship and an ID that belongs to the actor. A repeated request is
%% found by that ID and says the same, whatever number the record has now.
gate_write(Role,#{<<"key">> := Key,<<"version">> := Number}=Command,#{<<"id">> := Id}=Bound,Live) ->
    gate_writer(Role,Command),
    Said = fun(Whole) -> maps:without([<<"version">>,<<"seen">>],Whole) end,
    case prior(Id,Key,Live) of
        none ->
            {_,Previous,Seen} = Last = gate_row(Key,Live),
            gate_fresh(Number =:= gate_number(Role,Seen)),
            ok = gate_draft(Command,Previous),
            gate_commit(Role,Command,Bound,Last,Live);
        Saved ->
            gate_fresh(Said(Saved) =:= Said(Bound) andalso gate_left(Saved,Number,Live)),
            {gate_receipt(Role,Command,Saved),replay}
    end.

%% `Command` has the number that the caller sent, and the ledger gets how many versions there are.
gate_commit(Role,Command,Bound,{V,Previous,Seen},Live) ->
    ok = gate_asks(Command,Previous),
    ?CHECK_CAPACITY(Command,Live),
    ok = gate_integrity(Command),
    ok = gate_vote(Command,Previous),
    Stored = gate_seen_by(Bound#{<<"version">> := V},Previous,Seen),
    _ = persist(Stored,Live),
    ok = gate_emit(Command,Previous,Live),
    {gate_receipt(Role,Command,Stored),commit}.

gate_authorized(Digest, Intent, {guarded,Source,Ns,Db}) ->
    Directory = gate_directory(Source,Ns),
    gate_route(Intent,{Source,Ns,Digest,Directory},Db).

-ifndef(AIV_SHARDS).
gate_route({_,Action},Context,Db) -> gate_transaction(Action,Context,Db);
gate_route(Action,Context,Db) -> gate_transaction(Action,Context,Db).
-endif.

gate_transaction(Action, {Source,Ns,Digest,Directory}, {postgres,Pool,Storage}) ->
    {Fingerprint,_,_} = Directory,
    {ok,Result} = pg_transaction(Pool,fun(Conn) ->
        {ok,Epoch} = pg_authorize(Conn,Storage,Fingerprint),
        {Schema,Seal} = Storage,
        Active = {Schema,Seal#{grant_epoch => Epoch}},
        Operation = fun() ->
            Answer = Action(Directory,Ns,Digest,{postgres,Conn,Active}),
            %% A stale grant rolls back even an INSERT that has completed.
            case gate_directory(Source,Ns) of
                {Fingerprint,_,_} -> ok;
                _ -> throw(aiv_stale_directory)
            end,
            Answer
        end,
        case Fingerprint of
            {issuer,Id,Serial,Hash} ->
                gate_online(Conn,Source,Ns,Id,Serial,Hash,Operation);
            _ -> Operation()
        end
    end,[{timeout,5000}]),
    Result.

%% No fallback to a local snapshot, including on replay and read. Keep
%% the same connection across the vote, any SQL waits and the final probe.
gate_online(Conn,{Path,Uid},Ns,Id,Serial,Hash,Operation) ->
    Socket = Path ++ ".issuer",
    {ok,#file_info{type=directory,uid=Uid,mode=Parent}} =
        file:read_link_info(filename:dirname(Socket)),
    8#700 = Parent band 8#7777,
    {ok,#file_info{uid=Uid,mode=Mode}} = file:read_link_info(Socket),
    8#140600 = Mode band 8#177777,
    {ok,S} = gen_tcp:connect({local,Socket},0,
          [binary,{active,false},{send_timeout,300},{send_timeout_close,true}],300),
    try
        gate_probe(Conn,S,Ns,Id,Serial,Hash),
        Answer = Operation(),
        gate_probe(Conn,S,Ns,Id,Serial,Hash),
        Answer
    after gen_tcp:close(S) end.

%% A copied response or a listener impersonating the issuer lacks the
%% matching fresh lock under the pinned login on this exact primary.
gate_probe(Conn,S,Ns,Id,Serial,Hash) ->
    Challenge = <<Serial:64,(crypto:strong_rand_bytes(16))/binary,Hash/binary>>,
    <<Hi:32,Lo:32,_/binary>> = crypto:hash(sha256,[<<"aiv/issuer/1",0>>,Ns,Challenge]),
    ok = gen_tcp:send(S,Challenge),
    {ok,<<Pid:32>>} = gen_tcp:recv(S,4,300),
    #{rows := [[true]]} = pg_cached(Conn,<<"aiv_issuer_probe">>,<<
        "SELECT EXISTS (SELECT FROM pg_catalog.pg_locks l "
        "JOIN pg_catalog.pg_stat_activity a ON a.pid=l.pid AND a.datid=l.database "
        "WHERE l.locktype='advisory' AND l.granted AND l.mode='ExclusiveLock' "
        "AND l.objsubid=1 AND l.classid=$1 AND l.objid=$2 AND l.pid=$3 "
        "AND a.datname=pg_catalog.current_database() AND a.usename=$4)"
    >>,[Hi,Lo,Pid,Id]),
    ok = gen_tcp:send(S,<<1>>),
    {ok,<<1>>} = gen_tcp:recv(S,1,300),
    ok.
