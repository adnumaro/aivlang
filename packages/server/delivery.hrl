%% Send one approved call for each claimed commit. The dispatcher owns the
%% selection, the lease and the attempt. This fragment adds the outcome.
%% The program is not in this process. Its operations and its entry's vote run
%% in another one, see delivery_apply.
%% The order of durable steps decides what a crash can mean.
%% 1. claim, state active       nothing left the host, another worker may retry
%% 2. mark, state sending       bytes may leave from here on
%% 3. commit the conclusion     the checked entry votes on it in the ledger
%% 4. finish, a final state or unknown
%% Only claim selects work to send, and it never selects sending or unknown.

%% The client takes the provider's credential out of the environment before
%% this host does any work.
delivery_start() ->
    ok = aiv_outbound:start(),
    delivery_program(delivery_roots()).

delivery(State,Pool,S,Workers,Limit,Open) ->
    %% Fail the pass before it claims work for a service that may not commit.
    ok = delivery_transaction(State,fun(_) -> ok end),
    Sources = maps:from_list([{Ticket,{Source,Revision}} || [Ticket,Source,Revision] <- Open]),
    Report = delivery_send(State,Pool,S,Sources,Workers,Limit,maps:keys(Sources),
                           #{claims=>0,worker_failures=>0}),
    %% A sender that died after its mark leaves an expired lease. Nobody can
    %% tell whether the request arrived.
    pg_query(Pool, <<"UPDATE ",S/binary,".jobs SET state='unknown',expires=NULL "
                     "WHERE state='sending' AND expires<=clock_timestamp()">>,[]),
    {_, Deadline} = delivery_policy(),
    %% The claim that finds an expired third attempt only marks it dead. Its
    %% program still has to learn that nothing was sent.
    #{rows := Dead} = pg_query(Pool, <<
        "SELECT ticket FROM ",S/binary,".jobs WHERE state='dead' AND ticket=ANY($1) ORDER BY ticket"
    >>,[maps:keys(Sources)]),
    lists:foreach(fun([Ticket]) ->
        delivery_kept(fun() -> delivery_unsent(State,Ticket,maps:get(Ticket,Sources),{unsent,unreachable}) end)
    end,Dead),
    #{rows := Unknown} = pg_query(Pool, <<
        "SELECT j.ticket,j.owner,o.started+$2::bigint*interval '1 second'<=clock_timestamp() "
        "FROM ",S/binary,".jobs j JOIN ",S/binary,".ownership o USING(ticket,attempt,owner) "
        "WHERE j.state='unknown' AND j.ticket=ANY($1) ORDER BY j.ticket"
    >>,[maps:keys(Sources),Deadline]),
    lists:foreach(fun([Ticket,Owner,Late]) ->
        case delivery_kept(fun() -> delivery_resolve(State,Pool,S,maps:get(Ticket,Sources),Ticket,Owner,Late) end) of
            %% The deadline also ends a delivery whose conclusion nobody can compute.
            kept when Late -> delivery_finish(Pool,S,Ticket,Owner,<<"escalated">>);
            _ -> ok
        end
    end,Unknown),
    Report#{review=>delivery_review(State,Pool,S,Sources)}.

%% Whatever goes wrong with one delivery stays with it. It keeps its state for
%% the next pass, and the deadline ends it. A broken connection fails the next
%% statement of the pass itself.
delivery_kept(Fun) -> try Fun() catch _:_ -> kept end.

%% Runs beside the temporary selection. Only this pass can find the frames.
delivery_open(Queue,S) ->
    #{rows := Rows} = pg_query(Queue, <<
        "SELECT a.ticket,a.source,a.revision FROM pg_temp.aiv_selection a "
        "JOIN ",S/binary,".jobs j USING(ticket) WHERE j.state NOT IN ('sent','refused','cancelled')"
    >>,[]),
    Rows.

%% Each pass tries a ticket once. A peer that is down cannot use up the three
%% attempts in a single run.
delivery_send(_,_,_,_,_,0,_,Report) -> Report;
delivery_send(_,_,_,_,_,_,[],Report) -> Report;
delivery_send(State,Pool,S,Sources,Workers,Budget,Tickets,Report) ->
    {Lease,_} = delivery_policy(),
    case claim(Pool,S,min(Workers,Budget),<<"ticket=ANY($2) AND ">>,[Tickets],Lease) of
        [] -> Report;
        Leases ->
            Watch = [begin
                Source = maps:get(Ticket,Sources),
                {Pid,Ref} = spawn_monitor(fun() ->
                    process_flag(sensitive,true),
                    delivery_one(State,Pool,S,Source,Ticket,Owner),
                    exit(delivered)
                end),
                {Pid,Ref,Ticket,Owner}
            end || {Ticket,Owner} <- Leases],
            Failures = length([failed || Worker <- Watch, delivery_join(Pool,S,Worker) =:= failed]),
            #{claims := Claims, worker_failures := Failed} = Report,
            delivery_send(State,Pool,S,Sources,Workers,Budget-length(Leases),
                          Tickets -- [Ticket || {Ticket,_} <- Leases],
                          Report#{claims:=Claims+length(Leases),worker_failures:=Failed+Failures})
    end.

%% The client bounds the call and the database bounds each statement.
%% Release only succeeds before the mark. After it the lease has to expire.
delivery_join(Pool,S,{Pid,Ref,Ticket,Owner}) ->
    receive
        {'DOWN',Ref,process,Pid,delivered} -> ok;
        {'DOWN',Ref,process,Pid,_} -> _ = release(Pool,S,Ticket,Owner), failed
    end.

%% Send a commit only while it is still the current revision of its record. The
%% program settles the current record, so an answer to an older request would
%% be applied to a decision that no longer holds.
delivery_one(State,Pool,S,Source,Ticket,Owner) ->
    {Key,Value} = delivery_load(State,Source),
    Route = maps:get(?AIV_FIELD,Value),
    {Lease,_} = delivery_policy(),
    %% Check again under the last permission. Connecting can take a while.
    Mark = fun() ->
        delivery_current(State,Source) andalso delivery_mark(Pool,S,Ticket,Owner,Lease)
    end,
    Outcome = case delivery_current(State,Source) of
        true -> delivery_call({Route,send},Ticket,Value,Mark);
        false -> {unsent,denied}
    end,
    case Outcome of
        {unsent,_} ->
            case delivery_current(State,Source) of
                true ->
                    _ = release(Pool,S,Ticket,Owner),
                    %% After the last attempt the program learns that nothing was sent.
                    case pg_query(Pool, <<"SELECT 1 FROM ",S/binary,".jobs WHERE ticket=$1 AND state='dead'">>,[Ticket]) of
                        #{rows := [_]} -> delivery_unsent(State,Ticket,Source,Outcome);
                        _ -> ok
                    end;
                false ->
                    pg_query(Pool, <<"UPDATE ",S/binary,".jobs j SET state='cancelled',expires=NULL WHERE ",
                                     (live_grant(S))/binary>>,[Ticket,Owner])
            end;
        _ ->
            Final = delivery_state(element(1,Outcome)),
            case delivery_conclude(State,Ticket,element(1,Outcome),Key,{Route,send},Outcome) of
                rejected -> delivery_finish(Pool,S,Ticket,Owner,<<"escalated">>);
                _ -> delivery_finish(Pool,S,Ticket,Owner,Final)
            end
    end.

delivery_mark(Pool,S,Ticket,Owner,Lease) ->
    #{num_rows := N} = pg_query(Pool, <<
        "UPDATE ",S/binary,".jobs j SET state='sending',"
        "expires=clock_timestamp()+$3::bigint*interval '1 second' WHERE ",(live_grant(S))/binary
    >>,[Ticket,Owner,Lease]),
    N =:= 1.

%% When a newer revision owns the record, this attempt has nothing to settle.
delivery_unsent(State,Ticket,Source,Outcome) ->
    case delivery_current(State,Source) of
        true ->
            {Key,#{?AIV_FIELD := Route}} = delivery_load(State,Source),
            delivery_conclude(State,Ticket,unsent,Key,{Route,send},Outcome);
        false -> superseded
    end.

delivery_state(answered) -> <<"sent">>;
delivery_state(refused) -> <<"refused">>;
delivery_state(unknown) -> <<"unknown">>.

%% An unknown delivery is never sent again. First look for a conclusion that
%% was committed just before a crash. Then ask the provider, if the operator
%% declared how. A person takes over after the deadline.
delivery_resolve(State,Pool,S,Source,Ticket,Owner,Late) ->
    {Key,#{?AIV_FIELD := Route}} = delivery_load(State,Source),
    Finish = fun(Final) -> delivery_finish(Pool,S,Ticket,Owner,Final) end,
    case [Kind || Kind <- [answered,refused,lookup], delivery_concluded(State,Ticket,Kind,Key)] of
        [refused|_] -> Finish(<<"refused">>);
        [_|_] -> Finish(<<"sent">>);
        [] ->
            case delivery_conclude(State,Ticket,unknown,Key,{Route,send},{unknown,interrupted,[]}) of
                rejected -> Finish(<<"escalated">>);
                _ ->
                    case delivery_lookup(State,Ticket,Key,{Route,lookup}) of
                        settled -> Finish(<<"sent">>);
                        rejected -> Finish(<<"escalated">>);
                        open when Late -> Finish(<<"escalated">>);
                        open -> ok
                    end
            end
    end.

%% A lookup settles a delivery only with a declared response from which the
%% program concludes something new. Its own Unknown proves nothing.
delivery_lookup(State,Ticket,Key,Role) ->
    case delivery_target(Role) of
        none -> open;
        _ ->
            {_,Current} = delivery_transaction(State,fun(Ledger) -> row(Key,Ledger) end),
            case delivery_call(Role,Ticket,Current,fun() -> true end) of
                Outcome when element(1,Outcome) =:= answered; element(1,Outcome) =:= refused ->
                    case delivery_conclude(State,Ticket,lookup,Key,Role,Outcome) of
                        unchanged -> open;
                        rejected -> rejected;
                        _ -> settled
                    end;
                _ -> open
            end
    end.

%% The ticket is a keyed digest of the exact committed request, so it is the
%% same after a restart and after a storage key rotation. The host writes it
%% into the input that the manifest names as the key, whatever the program put
%% there. The provider then sees one key per commit.
delivery_call(Role,Ticket,Value,Mark) ->
    Token = binary:encode_hex(Ticket,lowercase),
    Record = decode_record(aiv_schema(),Value),
    {Module,Function,Tag,Kinds} = delivery_request(Role),
    case delivery_apply({Module,Function},[Token,Record],
                        fun(Input) -> delivery_input(Tag,Kinds,Input) end) of
        {ok,Input} ->
            {Call,Position} = delivery_target(Role),
            [_|Args] = tuple_to_list(setelement(Position+1,Input,Token)),
            aiv_outbound:deliver(Call,Args,Mark);
        %% Without a request nothing is sent, whoever failed.
        failed -> {unsent,denied};
        lost -> {unsent,denied}
    end.

%% The host passes the outcome that it observed. The program can choose a
%% wrong stage for it, and the queue still records what really happened.
delivery_conclude(State,Ticket,Kind,Key,Role,Outcome) ->
    Id = delivery_id(Ticket,Kind),
    delivery_transaction(State,fun(Ledger) ->
        case delivery_known(Id,Key,Ledger) of
            false ->
                {Version,Value} = row(Key,Ledger),
                Shape = aiv_schema(),
                Record = decode_record(Shape,Value),
                Command = delivery_signed(#{<<"id">> => Id,<<"key">> => Key,<<"version">> => Version},Ledger),
                case delivery_apply(delivery_settle(Role),[Record,Outcome],
                                    fun(Result) -> delivery_next(Shape,Value,Command,Result) end) of
                    {ok,{#{<<"value">> := Next} = Whole,Bytes}} ->
                        {Entry,Arguments} = delivery_vote(Key,decode_record(Shape,Next),Record),
                        case delivery_apply(Entry,Arguments,fun delivery_verdict/1) of
                            {ok,commit} ->
                                _ = persist(Bytes,Whole,Ledger),
                                committed;
                            lost -> exit(lost);
                            _ -> rejected
                        end;
                    {ok,Same} -> Same;
                    failed -> rejected;
                    %% Nobody computed a conclusion. Stop like a sender that
                    %% died. The delivery keeps its state and is never sent again.
                    lost -> exit(lost)
                end;
            true -> duplicate
        end
    end).

%% A conclusion is useful only if the ledger can keep it. Encode the command
%% here, where a failure belongs to this delivery alone. A frame takes 40 bytes
%% of its limit for itself, see seal_pack.
delivery_next(Shape,Value,Command,Result) ->
    case web_encode(Shape,Result) of
        Value -> unchanged;
        #{?AIV_FIELD := Tag} = Next ->
            %% A new revision with a tag that asks is a new request with a new
            %% key. Only a client may ask for that.
            case lists:member(Tag,?AIV_ASKED) of
                true -> rejected;
                false ->
                    Whole = Command#{<<"value">> => Next},
                    Bytes = iolist_to_binary(json:encode(Whole)),
                    true = byte_size(Bytes) =< ?MAX_FRAME - 40,
                    {Whole,Bytes}
            end
    end.

delivery_concluded(State,Ticket,Kind,Key) ->
    delivery_transaction(State,fun(Ledger) -> delivery_known(delivery_id(Ticket,Kind),Key,Ledger) end).

%% Has the queue recorded this conclusion? Nobody else's revision counts.
delivery_known(Id,Key,Ledger) ->
    case prior(Id,Key,Ledger) of
        none -> false;
        Command -> Signed = delivery_signed(maps:remove(<<"actor">>,Command),Ledger), Signed = Command, true
    end.

%% Every revision of a guarded service names its author. The queue signs as
%% itself, with a label that no person's reference can have. A service whose
%% grants are disabled takes no revision from anybody, so the queue waits too.
-ifdef(AIV_GATED).
delivery_signed(#{<<"key">> := Key} = Command,{postgres,_,{<<"aiv_tx_",Ns/binary>>,_}}) ->
    Queue = crypto:hash(sha256,[<<"aiv/access/2/queue">>,0,Ns,0,Key]),
    Command#{<<"actor">> => binary:encode_hex(Queue,lowercase)}.

delivery_enabled(Conn,Schema) ->
    #{rows := [[true]]} = pg_query(Conn, <<
        "SELECT grant_epoch>0 AND grant_digest<>'' FROM ",Schema/binary,".contract WHERE singleton"
    >>,[]),
    ok.
-else.
delivery_signed(Command,_) -> Command.
delivery_enabled(_,_) -> ok.
-endif.

delivery_id(Ticket,Kind) ->
    binary:encode_hex(crypto:hash(sha256,[<<"aiv/delivery/1">>,0,atom_to_binary(Kind),0,Ticket]),lowercase).

%% A conclusion asks two children, and each may take ten seconds.
delivery_transaction({postgres,Pool,Storage},Fun) ->
    {ok,Result} = pg_transaction(Pool,fun(Conn) ->
        pg_authorize(Conn,Storage),
        ok = delivery_enabled(Conn,element(1,Storage)),
        Fun({postgres,Conn,Storage})
    end,[{timeout,25000}]),
    Result.

delivery_load(State,{Source,Revision}) ->
    delivery_transaction(State,fun({postgres,Conn,{Schema,Seal}}) ->
        #{<<"key">> := Key,<<"value">> := Value} = pg_load(Conn,Seal,<<"aiv_delivery">>, <<
            "SELECT " ?AIV_COLUMNS " FROM ",Schema/binary,".ledger WHERE entity_key=$1 AND revision=$2"
        >>,[Source,Revision]),
        {Key,Value}
    end).

delivery_current({postgres,_,{_,Seal}} = State,{Source,Revision}) ->
    delivery_transaction(State,fun({postgres,Conn,{Schema,_}}) ->
        #{<<"version">> := Version} = pg_load(Conn,Seal,<<"aiv_by_key">>,pg_latest(Schema),[Source]),
        Version+1 =:= Revision
    end).

%% A slow sender can finish after another process called its delivery unknown.
%% The recorded owner still holds the only answer.
delivery_finish(Pool,S,Ticket,Owner,<<"sent">>) ->
    pg_query(Pool, <<
        "WITH completed AS (UPDATE ",S/binary,".jobs SET state='sent',expires=NULL "
        "WHERE ticket=$1 AND owner=$2 AND state IN ('sending','unknown') RETURNING ticket,owner) "
        "INSERT INTO ",S/binary,".inbox(ticket,owner) SELECT * FROM completed"
    >>,[Ticket,Owner]);
delivery_finish(Pool,S,Ticket,Owner,Final) ->
    pg_query(Pool, <<
        "UPDATE ",S/binary,".jobs SET state=$3,expires=NULL "
        "WHERE ticket=$1 AND owner=$2 AND state IN ('sending','unknown')"
    >>,[Ticket,Owner,Final]).

%% Name the records that a person may have to look at. No field value leaves.
delivery_review(State,Pool,S,Sources) ->
    #{rows := Rows} = pg_query(Pool, <<
        "SELECT ticket,state FROM ",S/binary,".jobs "
        "WHERE state IN ('unknown','escalated','dead') AND ticket=ANY($1) ORDER BY ticket LIMIT 32"
    >>,[maps:keys(Sources)]),
    [begin
        {Key,_} = delivery_load(State,maps:get(Ticket,Sources)),
        #{key=>Key,state=>Name,ticket=>binary:encode_hex(Ticket,lowercase)}
    end || [Ticket,Name] <- Rows].
