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
%% Between the answer and step 4 the answer is in this process alone. If the
%% ledger does not take it, the queue does. If neither does, the pass ends with
%% an error that names the delivery.

%% The client takes the provider's credential out of the environment before
%% this host does any work.
delivery_start() ->
    ok = aiv_outbound:start(),
    delivery_program(delivery_roots()).

%% Work on the open tickets of one scan. An answer can commit the next request
%% of a sequence, so go round until none did. The ledger is read once in a
%% pass: a follow-up is staged from its own revision, and a page costs the same
%% behind any history. It takes the place of the request that led to it, so the
%% limit still counts decisions. No ticket is tried twice in a pass.
delivery(State,Selection,Pool,S,Workers,Limit,Open) ->
    %% Fail the pass before it claims work for a service that may not commit.
    ok = delivery_transaction(State,fun(_) -> ok end),
    {_,_,Dispatch,_} = Selection,
    <<"aiv_events_",Ns/binary>> = S,
    persistent_term:put(delivery_answers,veil(Ns,Dispatch)),
    persistent_term:put(delivery_mark,mark(Ns,Dispatch)),
    delivery_rounds(State,Selection,Pool,S,Workers,Limit,Open,#{},
                    #{claims=>0,worker_failures=>0,followed=>0}).

delivery_rounds(State,Selection,Pool,S,Workers,Limit,Sources,Before,Report) ->
    {Next,Done} = delivery_round(State,Pool,S,Workers,Limit,Sources,Report),
    All = maps:merge(Before,Sources),
    case Next of
        [] -> maps:merge(Done,delivery_review(State,Selection,Pool,S,All));
        _ ->
            More = delivery_stage(State,Selection,Pool,S,Next),
            #{followed := N} = Done,
            delivery_rounds(State,Selection,Pool,S,Workers,map_size(More),More,All,Done#{followed:=N+map_size(More)})
    end.

%% Read each follow-up back as the walk would read it, so both give it the same
%% ticket. Stage it under the lock of a scan. A scan that began before would
%% find a job that is not in its snapshot of the ledger. It belongs to the
%% decision of the request that led to it. If a person closed that one
%% meanwhile, this one begins closed.
delivery_stage(State,{_,_,Key,Epoch} = Selection,Pool,S,Next) ->
    <<"aiv_events_",Ns/binary>> = S,
    Read = [delivery_transaction(State,fun({postgres,Conn,{Schema,Seal}}) ->
        #{rows := [Row]} = pg_query(Conn, <<
            "SELECT " ?AIV_COLUMNS " FROM ",Schema/binary,".ledger WHERE entity_key=$1 AND revision=$2"
        >>,[Source,Revision]),
        {#{<<"value">> := #{?AIV_FIELD := Tag}} = Command,Texts} = pg_original(Seal,Row),
        {ok,Ticket} = selected(Selection,Command,Texts),
        {Ticket,{Source,Revision,delivery_count(Tag,Steps)},commit(Ns,Key,Texts),Parent,Source,Revision}
    end) || {Parent,{Source,Revision,Steps}} <- Next],
    walk(Pool,fun(Queue) ->
        lock(Queue,S),
        fence(Queue,S,Epoch),
        Insert = fun(Part) -> pg_query(Queue, <<
            "INSERT INTO ",S/binary,".jobs(ticket,commit,root,source,revision,state) "
            "SELECT n.ticket,n.commit,p.root,n.source,n.revision,"
            "CASE WHEN p.root IN (SELECT root FROM ",S/binary,".closed) THEN 'cancelled' ELSE 'pending' END "
            "FROM unnest($1::bytea[],$2::bytea[],$3::bytea[],$4::bytea[],$5::bigint[]) "
            "n(ticket,commit,parent,source,revision) "
            "JOIN ",S/binary,".jobs p ON p.ticket=n.parent ON CONFLICT DO NOTHING"
        >>,[[element(I,Each) || Each <- Part] || I <- [1,3,4,5,6]]) end,
        lists:foreach(Insert,parts(4096,Read))
    end),
    #{Ticket => Follow || {Ticket,Follow,_,_,_,_} <- Read}.

delivery_round(State,Pool,S,Workers,Limit,Sources,Before) ->
    %% Page in ticket order, with one budget across the pages. A ticket in the
    %% last page can be the only pending job in a large unresolved queue.
    Pages = parts(4096,lists:sort(maps:keys(Sources))),
    End = maps:get(claims,Before)+Limit,
    {Sent,Report} = lists:foldl(fun(Tickets,{_,#{claims := Claims}} = Done) ->
        delivery_send(State,Pool,S,Sources,Workers,End-Claims,Tickets,Done)
    end,{[],Before},Pages),
    %% A sender that died after its mark leaves an expired lease. Nobody can
    %% tell whether the request arrived.
    pg_query(Pool, <<"UPDATE ",S/binary,".jobs SET state='unknown',expires=NULL "
                     "WHERE state='sending' AND expires<=statement_timestamp()">>,[]),
    Recalled = lists:foldl(fun(Tickets,Next) ->
        delivery_recover(State,Pool,S,Sources,Tickets,{<<>>,<<>>},Next)
    end,[],Pages),
    {Dead,Unknown} = delivery_turn(Pool,S,Pages,Limit),
    %% The claim that finds an expired third attempt only marks it dead. Its
    %% program still has to learn that nothing was sent.
    delivery_dead(State,Pool,S,Sources,Dead),
    %% Send each worker its own locator. Capturing Sources in its closure
    %% would copy the whole backlog once for every lookup.
    Lookups = [[Ticket,Owner,Late,maps:get(Ticket,Sources)] || [Ticket,Owner,Late] <- Unknown],
    Found = delivery_each(Workers,Lookups,fun([Ticket,Owner,Late,Source]) ->
        case delivery_kept(fun() -> delivery_resolve(State,Pool,S,Source,Ticket,Owner,Late) end) of
            %% The deadline also ends a delivery whose conclusion nobody can compute.
            kept when Late -> delivery_finish(Pool,S,Source,Ticket,Owner,<<"escalated">>,[]), none;
            {unstored,One} -> exit({unstored,One});
            Next -> Next
        end
    end),
    {[Each || {_,Next} = Each <- Sent ++ Recalled ++ Found, Next =/= none],Report}.

%% Several answers may belong to one ticket. The pair is unique, and advancing
%% by it still works when a conclusion consumes a row. Even 32 sealed
%% outcomes of 1.25 MiB each fit in the client's 48 MiB result.
delivery_recover(State,Pool,S,Sources,Tickets,{After,Last},Next) ->
    #{rows := Rows} = pg_query(Pool, <<
        "SELECT a.ticket,j.owner,a.result,a.outcome FROM ",S/binary,".answers a LEFT JOIN ",S/binary,".jobs j USING(ticket) "
        "WHERE a.outcome IS NOT NULL AND NOT a.closed AND a.ticket=ANY($1) AND (a.ticket,a.result)>($2,$3) "
        "ORDER BY a.ticket,a.result LIMIT 32"
    >>,[Tickets,After,Last]),
    More = lists:foldl(fun([Ticket,Owner,Result,Sealed],All) ->
        case delivery_round_step(fun() ->
            delivery_recall(State,Pool,S,maps:get(Ticket,Sources),Ticket,Owner,Result,Sealed)
        end) of
            none -> All;
            Follow -> [{Ticket,Follow}|All]
        end
    end,Next,Rows),
    case length(Rows) of
        32 ->
            [At,_,Result,_] = lists:last(Rows),
            delivery_recover(State,Pool,S,Sources,Tickets,{At,Result},More);
        _ -> More
    end.

%% Only expose a dead ticket for review after trying its Unsent conclusion.
%% A crash before this update leaves it at the front of the next pass.
delivery_dead(_,_,_,_,[]) -> ok;
delivery_dead(State,Pool,S,Sources,Dead) ->
    Tickets = [Ticket || [Ticket] <- Dead],
    lists:foreach(fun(Ticket) ->
        delivery_kept(fun() -> delivery_unsent(State,Ticket,maps:get(Ticket,Sources),{unsent,unreachable}) end)
    end,Tickets),
    pg_query(Pool, <<
        "UPDATE ",S/binary,".jobs SET asked=clock_timestamp() WHERE state='dead' AND ticket=ANY($1)"
    >>,[Tickets]).

%% The oldest unknown jobs across the whole scan get one turn, irrespective
%% of ticket order. Give dead jobs a separate turn too, so checking an old
%% outage for missing Unsent conclusions cannot monopolize every pass.
delivery_turn(_,_,[],_) -> {[],[]};
delivery_turn(Pool,S,Pages,Capacity) ->
    %% A round of follow-ups can include answers saved by many earlier passes.
    Limit = min(Capacity,4096),
    tx(Pool,fun(Queue) ->
        pg_query(Queue,<<"CREATE TEMP TABLE aiv_turn(ticket bytea PRIMARY KEY) ON COMMIT DROP">>,[]),
        lists:foreach(fun(Tickets) ->
            pg_query(Queue,<<"INSERT INTO pg_temp.aiv_turn SELECT unnest($1::bytea[])">>,[Tickets])
        end,Pages),
        {_,Deadline} = delivery_policy(),
        #{rows := Dead} = pg_query(Queue, <<
            "SELECT j.ticket FROM ",S/binary,".jobs j JOIN pg_temp.aiv_turn USING(ticket) "
            "WHERE j.state='dead' ORDER BY j.asked NULLS FIRST,j.ticket LIMIT $1 FOR UPDATE OF j SKIP LOCKED"
        >>,[Limit]),
        #{rows := Unknown} = pg_query(Queue, <<
            "WITH turn AS (SELECT j.ticket,o.started FROM ",S/binary,".jobs j JOIN pg_temp.aiv_turn USING(ticket) "
            "JOIN ",S/binary,".ownership o USING(ticket,attempt,owner) "
            "WHERE j.state='unknown' ORDER BY coalesce(j.asked,o.started),j.ticket LIMIT $2 FOR UPDATE OF j SKIP LOCKED) "
            "UPDATE ",S/binary,".jobs j SET asked=clock_timestamp() FROM turn t WHERE j.ticket=t.ticket "
            "RETURNING j.ticket,j.owner,t.started+$1::bigint*interval '1 second'<=clock_timestamp()"
        >>,[Deadline,Limit]),
        {Dead,Unknown}
    end).

%% A few at a time, each in a process of its own. Each one may have an answer in
%% hand, so all of a group end before the pass gives up.
delivery_each(_,[],_) -> [];
delivery_each(Workers,Items,Fun) ->
    {Group,Rest} = lists:split(min(Workers,length(Items)),Items),
    Watch = [begin
        {_,Ref} = spawn_monitor(fun() ->
            process_flag(sensitive,true),
            exit({done,delivery_kept(fun() -> Fun(Item) end)})
        end),
        {hd(Item),Ref}
    end || Item <- Group],
    Results = [{Ticket,receive
        {'DOWN',Ref,process,_,{done,Next}} -> Next;
        {'DOWN',Ref,process,_,_} -> kept
    end} || {Ticket,Ref} <- Watch],
    Lost = [One || {_,{unstored,One}} <- Results],
    Lost =:= [] orelse delivery_unstored(Lost),
    [{Ticket,case Next of kept -> none; _ -> Next end} || {Ticket,Next} <- Results] ++ delivery_each(Workers,Rest,Fun).

%% One step for one delivery. Its failure is its own.
delivery_round_step(Fun) ->
    case delivery_kept(Fun) of
        {unstored,One} -> delivery_unstored([One]);
        kept -> none;
        Next -> Next
    end.

%% Whatever goes wrong with one delivery stays with it. It keeps its state for
%% the next pass, and the deadline ends it. A broken connection fails the next
%% statement of the pass itself. Only an answer that nothing took gets out.
delivery_kept(Fun) ->
    try Fun() catch exit:{unstored,One} -> {unstored,One}; _:_ -> kept end.

%% The database can be away for a moment, or refuse a write. Ask again after
%% each of these pauses. A program that gave no answer twice has had its tries.
delivery_again(Fun,Pauses) ->
    try {ok,Fun()} catch
        exit:lost -> failed;
        _:_ when Pauses =:= [] -> failed;
        _:_ -> timer:sleep(hd(Pauses)), delivery_again(Fun,tl(Pauses))
    end.

delivery_retold(Tell) -> delivery_again(Tell,[1000,2000,4000]).

%% Keep what the provider said. After half a minute of refusals this process
%% has the only copy, and it must not end in silence. The same holds if the
%% queue has another dispatch key by now. Its review can name the record and
%% cannot read what this process has sealed.
delivery_stored(Pool,S,Ticket,Answers,{Results,Write}) ->
    Keep = fun() ->
        _ = Write(),
        #{rows := [[Lost]]} = pg_query(Pool,<<
            "SELECT mark<>$1 AND EXISTS (SELECT FROM ",S/binary,".answers WHERE ticket=$2 AND result=ANY($3) AND NOT closed) "
            "FROM ",S/binary,".binding WHERE singleton"
        >>,[persistent_term:get(delivery_mark),Ticket,Results]),
        Lost
    end,
    case delivery_again(Keep,[500,1000,2000,4000,8000,16000]) of
        {ok,false} -> ok;
        _ -> exit({unstored,#{ticket=>binary:encode_hex(Ticket,lowercase),
                                   answers=>[delivery_shown(Answer) || Answer <- Answers]}})
    end.

delivery_named(Key,Fun) ->
    try Fun() catch exit:{unstored,One} -> exit({unstored,One#{key=>Key}}) end.

%% Nothing more is sent. The Kit prints what came and for which record.
delivery_unstored(Lost) -> throw({refused,#{unstored=>length(Lost),deliveries=>Lost}}).

%% The cursor keeps one snapshot beside this pass's temporary selection.
%% Only the locators and sequence counts survive the scan, including those
%% of former deliveries whose answers are still waiting for a review.
delivery_open(Queue,S,Late) ->
    pg_query(Queue, <<
        "DECLARE aiv_open NO SCROLL CURSOR FOR "
        "SELECT a.ticket,a.source,a.revision,a.steps FROM pg_temp.aiv_selection a "
        "JOIN ",S/binary,".jobs j USING(ticket) WHERE j.state NOT IN ('sent','refused','cancelled') "
        "OR j.ticket IN (SELECT ticket FROM ",(waiting(S))/binary," w)"
    >>,[]),
    delivery_open_pages(Queue,delivery_sources(Late,#{})).

delivery_open_pages(Queue,Before) ->
    case pg_forward(Queue,<<"aiv_open">>,1024) of
        [] -> pg_query(Queue,<<"CLOSE aiv_open">>,[]), Before;
        Rows -> delivery_open_pages(Queue,delivery_sources(Rows,Before))
    end.

delivery_sources(Rows,Before) ->
    lists:foldl(fun([Ticket,Source,Revision,Steps],All) ->
        All#{Ticket=>{Source,Revision,binary_to_term(Steps)}}
    end,Before,Rows).

%% Each pass tries a ticket once. A peer that is down cannot use up the three
%% attempts in a single run.
delivery_send(_,_,_,_,_,0,_,Done) -> Done;
delivery_send(_,_,_,_,_,_,[],Done) -> Done;
delivery_send(State,Pool,S,Sources,Workers,Budget,Tickets,{Next,Report} = Done) ->
    {Lease,_} = delivery_policy(),
    Requests = delivery_requests(State,Pool,S,Sources,min(Workers,Budget),Tickets),
    Busy = [Ticket || {Ticket,lost} <- Requests],
    Ready = maps:from_list([One || {_,Request} = One <- Requests, Request =/= lost]),
    %% The claim also ends a third attempt whose lease is over, so make it anyway.
    Leases = claim(Pool,S,min(Workers,Budget),<<"ticket=ANY($2) AND ">>,[maps:keys(Ready)],Lease),
    case Requests of
        [] -> Done;
        _ ->
            Watch = [begin
                Source = maps:get(Ticket,Sources),
                {Pid,Ref} = spawn_monitor(fun() ->
                    process_flag(sensitive,true),
                    exit({delivered,delivery_one(State,Pool,S,Source,Ticket,Owner,maps:get(Ticket,Ready))})
                end),
                {Pid,Ref,Ticket,Owner}
            end || {Ticket,Owner} <- Leases],
            Results = [{element(3,Worker),delivery_join(Pool,S,Worker)} || Worker <- Watch],
            %% Each one may have an answer in hand, so all of them end first.
            Lost = [One || {_,{unstored,One}} <- Results],
            Lost =:= [] orelse delivery_unstored(Lost),
            #{claims := Claims, worker_failures := Failed} = Report,
            delivery_send(State,Pool,S,Sources,Workers,Budget-length(Leases),
                          Tickets -- [Ticket || {Ticket,_} <- Requests],
                          {[{Ticket,After} || {Ticket,{ok,After}} <- Results] ++ Next,
                           Report#{claims:=Claims+length(Leases),
                                   worker_failures:=Failed+length(Busy)+length([failed || {_,failed} <- Results])}})
    end.

%% Ask the program for each request before the claim. A child that got no time
%% says something about this machine and nothing about the delivery, so it costs
%% no attempt. The commit does not change, and two passes may ask for the same.
delivery_requests(State,Pool,S,Sources,Count,Tickets) ->
    #{rows := Rows} = pg_query(Pool, <<
        "SELECT ticket FROM ",S/binary,".jobs WHERE ticket=ANY($1) AND attempt<3 AND "
        "(state='pending' OR (state='active' AND expires<=statement_timestamp())) ORDER BY ticket LIMIT $2"
    >>,[Tickets,Count]),
    Asked = [begin
        Source = maps:get(Ticket,Sources),
        {Pid,Ref} = spawn_monitor(fun() -> exit({request,delivery_request_for(State,Source,Ticket)}) end),
        {Ticket,Pid,Ref}
    end || [Ticket] <- Rows],
    [{Ticket,receive
        {'DOWN',Ref,process,Pid,{request,Request}} -> Request;
        {'DOWN',Ref,process,Pid,_} -> lost
    end} || {Ticket,Pid,Ref} <- Asked].

delivery_request_for(State,Source,Ticket) ->
    case delivery_current(State,Source) of
        true ->
            {_,#{?AIV_FIELD := Route} = Value} = delivery_load(State,Source),
            delivery_request({Route,send},Ticket,Value);
        %% The claim finds out the same and ends the delivery.
        false -> refused
    end.

%% The client bounds the call and the database bounds each statement.
%% Release only succeeds before the mark. After it the lease has to expire.
delivery_join(Pool,S,{Pid,Ref,Ticket,Owner}) ->
    receive
        {'DOWN',Ref,process,Pid,{delivered,Next}} -> {ok,Next};
        {'DOWN',Ref,process,Pid,{unstored,One}} -> {unstored,One};
        {'DOWN',Ref,process,Pid,_} -> _ = delivery_kept(fun() -> release(Pool,S,Ticket,Owner) end), failed
    end.

%% Send a commit only while it is still the current revision of its record. The
%% program settles the current record, so an answer to an older request would
%% be applied to a decision that no longer holds. Return the revision that asks
%% for the next call, or none.
delivery_one(State,Pool,S,Source,Ticket,Owner,Request) ->
    {Key,Value} = delivery_load(State,Source),
    Route = maps:get(?AIV_FIELD,Value),
    {Lease,_} = delivery_policy(),
    Mark = fun() -> delivery_mark(State,Source,Pool,S,Ticket,Owner,Lease) end,
    {Outcome,Heard} = case delivery_current(State,Source) of
        true -> delivery_call({Route,send},Request,Mark);
        false -> {{unsent,denied},none}
    end,
    case Outcome of
        {unsent,_} ->
            case delivery_current(State,Source) of
                true ->
                    _ = release(Pool,S,Ticket,Owner),
                    %% After the last attempt the program learns that nothing was sent.
                    case pg_query(Pool, <<"SELECT 1 FROM ",S/binary,".jobs WHERE ticket=$1 AND state='dead'">>,[Ticket]) of
                        #{rows := [_]} -> delivery_unsent(State,Ticket,Source,Outcome), none;
                        _ -> none
                    end;
                false ->
                    pg_query(Pool, <<"UPDATE ",S/binary,".jobs j SET state='cancelled',expires=NULL WHERE ",
                                     (live_grant(S))/binary>>,[Ticket,Owner]),
                    none
            end;
        _ ->
            Kind = element(1,Outcome),
            Reply = delivery_reply(Kind,Heard),
            Tell = fun() -> delivery_told(State,Ticket,Kind,Key,{Route,send},Outcome,Source) end,
            Told = delivery_retold(Tell),
            {Final,Next,Answer} = case Told of
                %% Nobody could read the reply, if there was one. A person may.
                {ok,{committed,_,_}} when Kind =:= unknown -> {<<"unknown">>,none,Reply};
                {ok,{duplicate,unknown}} -> {<<"unknown">>,none,Reply};
                {ok,{committed,After,Made}} -> {delivery_state(Kind),After,{concluded,Made}};
                {ok,{duplicate,Known,Made}} -> {delivery_state(Known),none,{concluded,Made}};
                {ok,{disputed,Known,Made,unread}} -> {delivery_state(Known),none,Made ++ Reply};
                {ok,{disputed,Known,Made,Other}} -> {delivery_state(Known),none,Made ++ Other};
                {ok,{late,unread}} -> {delivery_late(Kind),none,Reply};
                {ok,{late,Made}} -> {delivery_late(Kind),none,Made};
                {ok,unchanged} when Kind =:= unknown -> {<<"unknown">>,none,Reply};
                %% The ledger did not take it. The delivery stays unknown.
                failed -> {<<"unknown">>,none,delivery_saved(Kind,Key,{Route,send},Value,Outcome,Reply)};
                %% The provider answered, and the program did nothing with it or
                %% something that cannot be kept. This is not finished.
                _ -> {<<"escalated">>,none,Reply}
            end,
            delivery_named(Key,fun() -> delivery_finish(Pool,S,Source,Ticket,Owner,Final,Answer) end),
            Told =:= failed andalso exit(unsettled),
            Next
    end.

%% Hold off pg_migrate while the entity lock depends on this storage key.
%% Take the same entity lock as pg_receipt, on the connection that commits
%% the mark. The service login reads a fresh revision after the lock is ours.
%% Losing either connection cannot give the caller permission to send. Only
%% an acknowledged COMMIT returns true. A mark that survived a lost reply
%% expires into unknown, and release can only put back an active attempt.
delivery_mark(State,{<<Lock:32/signed,_/binary>>,_,_} = Source,Pool,S,Ticket,Owner,Lease) ->
    <<"aiv_events_",Ns/binary>> = S,
    tx(Pool,fun(Queue) ->
        pg_query(Queue,<<
            "WITH stable AS MATERIALIZED ("
            "SELECT pg_catalog.pg_advisory_xact_lock_shared(1095325200,pg_catalog.hashtext($1))) "
            "SELECT pg_catalog.pg_advisory_xact_lock(1095325202,$2) FROM stable"
        >>,[Ns,Lock]),
        case delivery_current(State,Source) of
            false -> false;
            true ->
                #{num_rows := N} = pg_query(Queue, <<
                    "UPDATE ",S/binary,".jobs j SET state='sending',"
                    "expires=clock_timestamp()+$3::bigint*interval '1 second' WHERE ",(live_grant(S))/binary
                >>,[Ticket,Owner,Lease]),
                N =:= 1
        end
    end).

%% When a newer revision owns the record, this attempt has nothing to settle.
delivery_unsent(State,Ticket,Source,Outcome) ->
    case delivery_current(State,Source) of
        true ->
            {Key,#{?AIV_FIELD := Route}} = delivery_load(State,Source),
            delivery_conclude(State,Ticket,unsent,Key,{Route,send},Outcome,Source);
        false -> superseded
    end.

%% What a conclusion in the ledger says about the job.
delivery_state(answered) -> <<"sent">>;
delivery_state(lookup) -> <<"sent">>;
delivery_state(refused) -> <<"refused">>;
delivery_state(unknown) -> <<"unknown">>;
delivery_state(_) -> <<"escalated">>.

%% What an answer means that came for a decision which nobody holds any more. A
%% refused call did nothing, so its ticket is closed. Anything else may have
%% moved money, and a person has to look.
delivery_late(unknown) -> <<"unknown">>;
delivery_late(refused) -> <<"refused">>;
delivery_late(_) -> <<"escalated">>.

%% An unknown delivery is never sent again. First look for a conclusion that
%% was committed just before a crash. Then ask the provider, if the operator
%% declared how. A person takes over after the deadline.
delivery_resolve(State,Pool,S,Source,Ticket,Owner,Late) ->
    {Key,#{?AIV_FIELD := Route}} = delivery_load(State,Source),
    Finish = fun(Final,Answers) ->
        delivery_named(Key,fun() -> delivery_finish(Pool,S,Source,Ticket,Owner,Final,Answers) end), none
    end,
    case delivery_conclude(State,Ticket,unknown,Key,{Route,send},{unknown,interrupted,[]},Source) of
        {duplicate,Known,Made} -> Finish(delivery_state(Known),{concluded,Made});
        Noted when Noted =:= rejected; Noted =:= full -> Finish(<<"escalated">>,[]);
        _ ->
            case delivery_lookup(State,Ticket,Key,{Route,lookup},Source) of
                {settled,Kind,Next,Answers} -> Finish(delivery_state(Kind),Answers), Next;
                {over,Answers} -> Finish(<<"escalated">>,Answers);
                {open,Answers} when Late -> Finish(<<"escalated">>,Answers);
                {open,Answers} -> delivery_named(Key,fun() -> delivery_stray(Pool,S,Source,Ticket,Answers) end), none
            end
    end.

%% A lookup settles a delivery only with a declared response from which the
%% program concludes something new. Its own Unknown proves nothing.
delivery_lookup(State,Ticket,Key,Role,Source) ->
    case delivery_target(Role) of
        none -> {open,[]};
        _ ->
            {_,_,Asked} = delivery_transaction(State,fun(Ledger) ->
                {_,Note} = delivery_concluded(Ticket,Key,Ledger),
                delivery_decision(Source,Note,Key,Ledger)
            end),
            {Outcome,Heard} = delivery_call(Role,delivery_request(Role,Ticket,Asked),fun() -> true end),
            Reply = delivery_reply(element(1,Outcome),Heard),
            case lists:member(element(1,Outcome),[answered,refused]) of
                false -> {open,Reply};
                true -> delivery_heard(State,Ticket,lookup,Key,Role,Outcome,Asked,Reply,Source)
            end
    end.

%% What becomes of a delivery that is unknown, now that there is an answer.
delivery_heard(State,Ticket,Kind,Key,Role,Outcome,Asked,Reply,Source) ->
    Tell = fun() -> delivery_told(State,Ticket,Kind,Key,Role,Outcome,Source) end,
    case delivery_retold(Tell) of
        {ok,{committed,Next,Made}} -> {settled,Kind,Next,{concluded,Made}};
        {ok,{duplicate,Known,Made}} -> {settled,Known,none,{concluded,Made}};
        {ok,{disputed,Known,Made,unread}} -> {settled,Known,none,Made ++ Reply};
        {ok,{disputed,Known,Made,Other}} -> {settled,Known,none,Made ++ Other};
        {ok,{late,unread}} -> {over,Reply};
        {ok,{late,Made}} -> {over,Made};
        {ok,unchanged} when Kind =:= lookup -> {open,[]};
        failed when Reply =:= [kept] -> {open,[]};
        failed -> {open,delivery_saved(Kind,Key,Role,Asked,Outcome,Reply)};
        _ -> {over,Reply}
    end.

%% The ticket is a keyed digest of the exact committed request, so it is the
%% same after a restart and after a storage key rotation. The host writes it
%% into the input that the manifest names as the key, whatever the program put
%% there. The provider then sees one key per commit.
delivery_request(Role,Ticket,Value) ->
    Token = binary:encode_hex(Ticket,lowercase),
    Record = decode_record(aiv_schema(),Value),
    {Module,Function,Tag,Kinds} = delivery_asks(Role),
    case delivery_apply({Module,Function},[Token,Record],
                        fun(Input) -> delivery_input(Tag,Kinds,Input) end) of
        {ok,Input} ->
            {_,Position} = delivery_target(Role),
            [_|Args] = tuple_to_list(setelement(Position+1,Input,Token)),
            {ok,Args};
        lost -> lost;
        _ -> refused
    end.

%% Without a request nothing is sent, whoever failed.
delivery_call(Role,{ok,Args},Mark) ->
    {Call,_} = delivery_target(Role),
    aiv_outbound:deliver(Call,Args,Mark);
delivery_call(_,_,_) -> {{unsent,denied},none}.

%% An answer is {Definite,{record,Next,Fields},Told} or {Definite,{reply,Heard},
%% Told}. It is definite if the provider gave a declared response. Told is none,
%% or what the program still has to conclude from: {Kind,Role,Outcome}.
delivery_reply(_,none) -> [];
delivery_reply(Kind,Heard) -> [{Kind =/= unknown,{reply,Heard},none}].

%% The ledger took no conclusion. What the program makes of the answer needs no
%% ledger. If the program gives nothing either, the reply has to do. Keep the
%% outcome with it, so that the next pass can conclude without asking anybody.
delivery_saved(unknown,_,_,_,_,Reply) -> Reply;
delivery_saved(Kind,Key,Role,Value,Outcome,Reply) ->
    Kept = case delivery_kept(fun() -> delivery_made(answered,Key,Role,Value,Outcome) end) of
        {late,[_|_] = Made} -> Made;
        _ -> Reply
    end,
    [setelement(3,Answer,{Kind,Role,Outcome}) || Answer <- Kept].

%% Conclude from an answer that the queue has kept, whatever became of its
%% delivery since. Nobody is asked. If it fails again, the next pass tries.
delivery_recall(State,Pool,S,Source,Ticket,Owner,Result,Sealed) ->
    Told = unveiled(persistent_term:get(delivery_answers),{outcome,Ticket,Result},Sealed),
    {Kind,Role,Outcome} = binary_to_term(Told,[safe]),
    {Key,Value} = delivery_load(State,Source),
    Finish = fun(Final,Answers) ->
        delivery_named(Key,fun() -> delivery_kept_ends(Pool,S,Source,Ticket,Owner,Final,Answers,Result) end), none
    end,
    case delivery_heard(State,Ticket,Kind,Key,Role,Outcome,Value,[kept],Source) of
        {settled,Concluded,Next,Answers} -> Finish(delivery_state(Concluded),Answers), Next;
        {over,Answers} -> Finish(<<"escalated">>,Answers);
        {open,_} -> none
    end.

%% The provider answered, and the ledger has no room for what the program made
%% of it. Ask the program once more, about the record as it was, so that it can
%% say so and keep what it has. A person still has to look.
delivery_told(State,Ticket,Kind,Key,Role,Outcome,Source) ->
    case delivery_conclude(State,Ticket,Kind,Key,Role,Outcome,Source) of
        full ->
            Kept = element(tuple_size(Outcome),Outcome),
            _ = delivery_conclude(State,Ticket,full,Key,Role,{unknown,record_full,Kept},Source),
            full;
        Result -> Result
    end.

%% The host passes the outcome that it observed. The program can choose a
%% wrong stage for it, and the queue still records what really happened.
%% A ticket has one conclusion. A sender that wakes after its lease finds the
%% one that somebody else reached. The ledger keeps it. If this answer says
%% something else, a person has to see both.
delivery_conclude(State,Ticket,Kind,Key,Role,Outcome,Source) ->
    Id = delivery_id(Ticket,Kind),
    delivery_transaction(State,fun(Ledger) ->
        case delivery_concluded(Ticket,Key,Ledger) of
            %% The note is written once. A program may add to the record each
            %% time that it is told, and the lookup would never be asked.
            {none,Note} when Kind =/= unknown; Note =:= none ->
                case delivery_decision(Source,Note,Key,Ledger) of
                    {held,Version,Value} ->
                        delivery_commit(Id,Key,Version,Value,Role,Outcome,
                                        delivery_follows(delivery_allows(Kind,Source),Version,Note),Ledger);
                    {over,_,Value} -> delivery_made(Kind,Key,Role,Value,Outcome)
                end;
            {none,_} -> {duplicate,unknown};
            {{Known,Revision},Note} -> delivery_compared(Kind,Key,Role,Outcome,Source,Known,Revision,Note,Ledger)
        end
    end).

%% Compare an answer with the conclusion that the ledger has. Let the program
%% read it about the same record, with the same count of calls. A refusal, a
%% reply that nobody can read and a lookup from which the program concludes
%% nothing name no second charge.
delivery_compared(Kind,Key,Role,Outcome,Source,Known,Revision,Note,Ledger) ->
    {Id,_,_} = Source,
    Shape = aiv_schema(),
    {_,Value} = delivery_at(Id,Revision-1,Ledger),
    {_,Kept} = delivery_at(Id,Revision,Ledger),
    %% Two notes of the queue are conclusions too, and hold no answer.
    Made = [{true,delivery_record(Value,Kept),none} || Known =/= full, Known =/= unsent],
    Record = decode_record(Shape,Value),
    Steps = delivery_follows(delivery_allows(Kind,Source),Revision-1,Note),
    case element(1,Outcome) =:= answered andalso delivery_settled(Shape,Value,#{},Role,Record,Outcome,Steps) of
        false -> {duplicate,Known,Made};
        {ok,{_,#{<<"value">> := Kept}}} -> {duplicate,Known,Made};
        {ok,unchanged} when Kind =:= lookup -> {duplicate,Known,Made};
        {ok,{_,#{<<"value">> := Next}}} ->
            {Entry,Arguments} = delivery_vote(Key,decode_record(Shape,Next),Record),
            case delivery_apply(Entry,Arguments,fun delivery_verdict/1) of
                {ok,commit} -> {disputed,Known,Made,[{true,delivery_record(Value,Next),none}]};
                lost -> exit(lost);
                _ -> {disputed,Known,Made,unread}
            end;
        lost -> exit(lost);
        _ -> {disputed,Known,Made,unread}
    end.

%% What a person gets: the fields that a record has and the one before had not.
%% Among them is the reference that a person needs.
delivery_record(Value,Next) ->
    {record,Next,maps:filter(fun(Name,New) -> maps:get(Name,Value) =/= New end,Next)}.

%% Let the program settle the record that its decision still holds. The entry
%% votes on the result, and the ledger keeps it under the id of the conclusion.
delivery_commit(Id,Key,Version,Value,Role,Outcome,Steps,Ledger) ->
    Shape = aiv_schema(),
    Record = decode_record(Shape,Value),
    Command = delivery_signed(#{<<"id">> => Id,<<"key">> => Key,<<"version">> => Version},Ledger),
    case delivery_settled(Shape,Value,Command,Role,Record,Outcome,Steps) of
        {ok,{Asks,#{<<"value">> := Next} = Whole}} ->
            {Entry,Arguments} = delivery_vote(Key,decode_record(Shape,Next),Record),
            case delivery_apply(Entry,Arguments,fun delivery_verdict/1) of
                {ok,commit} ->
                    _ = persist(delivery_counted(Whole,Value,Ledger),Ledger),
                    {postgres,_,{_,Seal}} = Ledger,
                    [_,Source,Revision] = seal_metadata(Seal,Whole),
                    {committed,case Asks of
                        true -> {Source,Revision,Steps};
                        false -> none
                    end,[{true,delivery_record(Value,Next),none}]};
                lost -> exit(lost);
                _ -> rejected
            end;
        {ok,Same} -> Same;
        large -> full;
        failed -> rejected;
        %% Nobody computed a conclusion. Stop like a sender that
        %% died. The delivery keeps its state and is never sent again.
        lost -> exit(lost)
    end.

%% An answer belongs to the decision that asked for it. That decision holds
%% while the record is as its request left it. After the queue's note that the
%% outcome is unknown, people may still edit the record as long as they leave
%% the tag alone. Once it is over, return the last value that it had.
delivery_decision({Source,Revision,_},Note,Key,Ledger) ->
    {Version,Value} = row(Key,Ledger),
    At = fun(Number) -> {_,Old} = delivery_at(Source,Number,Ledger), Old end,
    case Note of
        _ when Version =:= Revision -> {held,Version,Value};
        _ when Note =:= Revision+1 ->
            #{?AIV_FIELD := Tag} = Noted = At(Note),
            case lists:all(fun(Number) -> maps:get(?AIV_FIELD,At(Number)) =:= Tag end,lists:seq(Note+1,Version)) of
                true -> {held,Version,Value};
                false -> {over,Version,Noted}
            end;
        _ -> {over,Version,At(Revision)}
    end.

%% An answer for a decision that is over changes nothing in the ledger. It
%% would close a newer decision that the provider never saw. Let the program
%% read it about its own decision, and let the entry judge that. A record that
%% it accepts is what the person gets, with the fields that would have changed.
%% Without such a record the reply itself has to do. A lookup counts only if the
%% program concludes something from it. That a provider does not find the charge
%% proves nothing, and a refused call did nothing.
delivery_made(refused,_,_,_,_) -> {late,[]};
delivery_made(unknown,_,_,_,_) -> {late,unread};
delivery_made(_,Key,Role,Value,Outcome) ->
    Shape = aiv_schema(),
    Prior = decode_record(Shape,Value),
    case delivery_apply(delivery_settle(Role),[Prior,Outcome],fun(Result) -> web_encode(Shape,Result) end) of
        {ok,Value} -> unchanged;
        {ok,Next} ->
            {Entry,Arguments} = delivery_vote(Key,decode_record(Shape,Next),Prior),
            case delivery_apply(Entry,Arguments,fun delivery_verdict/1) of
                {ok,commit} -> {late,[{true,delivery_record(Value,Next),none}]};
                lost -> exit(lost);
                _ -> {late,unread}
            end;
        lost -> exit(lost);
        _ -> {late,unread}
    end.

%% The conclusion of a ticket with its revision, and the revision of the note
%% that its outcome is unknown. Everybody asks in this order. The first question takes the lock of
%% the record, and nobody who waits for it holds a lock that the other needs.
delivery_concluded(Ticket,Key,Ledger) ->
    Find = fun(Kind) -> delivery_known(delivery_id(Ticket,Kind),Key,Ledger) end,
    Found = [{Kind,Find(Kind)} || Kind <- [answered,refused,lookup,full,unsent]],
    {case [One || {_,Revision} = One <- Found, Revision =/= none] of [One|_] -> One; [] -> none end,Find(unknown)}.

%% An answer leads on only from the request that it answers. If anybody has
%% changed the record since, that decision is over. So the requests of one
%% decision are neighbours in the ledger, and two sequences never share a
%% record.
delivery_follows({Revision,Steps},Revision,_) -> Steps;
delivery_follows({Asked,Steps},Revision,Revision) when Revision =:= Asked+1 -> Steps;
delivery_follows(_,_,_) -> none.

%% Only what the provider said can lead to another call. After an outcome that
%% nobody knows, or a request that never left, there is nothing to follow.
delivery_allows(Kind,{_,Revision,Steps}) when Kind =:= answered; Kind =:= refused; Kind =:= lookup -> {Revision,Steps};
delivery_allows(_,_) -> none.

%% Count the uses of each call since somebody decided. A revision continues a
%% sequence only if its id is the queue's own conclusion of an earlier ticket
%% of the record. It goes on from the count of that ticket, whatever is written
%% between the two. The program has no part in the number and cannot start it
%% again.
delivery_steps(Source,Id,Ticket,Tag) ->
    Earlier = case get(delivery_sequence) of {Source,Known} -> Known; _ -> #{} end,
    Steps = delivery_count(Tag,maps:get(Id,Earlier,#{})),
    put(delivery_sequence,{Source,maps:merge(Earlier,
        #{delivery_id(Ticket,Kind) => Steps || Kind <- [answered,refused,lookup]})}),
    term_to_binary(Steps).

delivery_count(Tag,Before) ->
    {Call,_} = delivery_target({Tag,send}),
    Before#{Call => maps:get(Call,Before,0)+1}.

%% An answer that asks for one call too many is still an answer. The program
%% keeps what it read and learns in the same revision that the next call will
%% not leave.
delivery_settled(Shape,Value,Command,Role,Record,Outcome,Steps) ->
    Settle = fun(Operation,From,Result,Allowed) ->
        delivery_apply(delivery_settle(Operation),[From,Result],
                       fun(Answer) -> delivery_next(Shape,Value,Command,Answer,Allowed) end)
    end,
    case Settle(Role,Record,Outcome,Steps) of
        {ok,{exhausted,Tag,Next}} ->
            Settle({Tag,send},decode_record(Shape,Next),{unsent,exhausted},none);
        Other -> Other
    end.

%% A conclusion is useful only if the ledger can keep it. Look at the size of the
%% command here, where a failure belongs to this delivery alone. The counts of the
%% readers come to it later, and they are never longer than this.
-define(DELIVERY_COUNTS,96).
delivery_next(Shape,Value,Command,Result,Steps) ->
    Whole = fun(Asks,Next) ->
        All = Command#{<<"value">> => Next},
        case iolist_size(seal_texts(All)) =< ?MAX_FRAME-?DELIVERY_COUNTS of
            true -> {Asks,All};
            false -> full
        end
    end,
    case web_encode(Shape,Result) of
        Value -> unchanged;
        #{?AIV_FIELD := Tag} = Next ->
            case lists:member(Tag,?AIV_ASKED) of
                false -> Whole(false,Next);
                true when Steps =:= none -> rejected;
                true ->
                    {Call,_} = delivery_target({Tag,send}),
                    Used = maps:get(Call,Steps,0),
                    case delivery_sequence(Call) of
                        Most when Used < Most -> Whole(true,Next);
                        %% Without an approved sequence a second use is a mistake.
                        1 -> rejected;
                        _ -> {exhausted,Tag,Next}
                    end
            end
    end.

%% The revision in which the queue recorded this conclusion. Somebody else's
%% revision with the same id does not count.
delivery_known(Id,Key,Ledger) ->
    case prior(Id,Key,Ledger) of
        none -> none;
        #{<<"key">> := Key,<<"version">> := Version} = Command ->
            case delivery_signed(maps:remove(<<"actor">>,Command),Ledger) of
                Command -> Version+1;
                _ -> none
            end
    end.

%% Every revision of a guarded service names its author. The queue signs as
%% itself, with a label that no person's reference can have. A service whose
%% grants are disabled takes no revision from anybody, so the queue waits too.
-ifdef(AIV_GATED).
delivery_signed(#{<<"key">> := Key} = Command,{postgres,_,{<<"aiv_tx_",Ns/binary>>,_}}) ->
    Command#{<<"actor">> => author(Ns,Key)}.

%% What the queue writes counts for whoever sees something of it, as the change of a person does.
delivery_counted(#{<<"key">> := Key} = Whole,Value,Ledger) ->
    {_,Value,Seen} = gate_row(Key,Ledger),
    gate_seen_by(Whole,Value,Seen).

delivery_enabled(Conn,Schema) ->
    #{rows := [[true]]} = pg_query(Conn, <<
        "SELECT grant_epoch>0 AND grant_digest<>'' FROM ",Schema/binary,".contract WHERE singleton"
    >>,[]),
    ok.
-else.
delivery_signed(Command,_) -> Command.
delivery_counted(Whole,_,_) -> Whole.
delivery_enabled(_,_) -> ok.
-endif.

%% A conclusion asks at most three children, and each may take ten seconds.
delivery_transaction(State,Fun) ->
    delivery_reading(State,fun({postgres,Conn,{Schema,_}} = Ledger) ->
        ok = delivery_enabled(Conn,Schema),
        Fun(Ledger)
    end).

%% A review also has to name a record while the grants are disabled.
delivery_reading({postgres,Pool,Storage},Fun) ->
    {ok,Result} = pg_transaction(Pool,fun(Conn) ->
        pg_authorize(Conn,Storage),
        Fun({postgres,Conn,Storage})
    end,[{timeout,35000}]),
    Result.

delivery_load(State,{Source,Revision,_}) ->
    delivery_transaction(State,fun(Ledger) -> delivery_at(Source,Revision,Ledger) end).

delivery_at(Source,Revision,{postgres,Conn,{Schema,Seal}}) ->
    #{<<"key">> := Key,<<"value">> := Value} = pg_load(Conn,Seal,<<"aiv_delivery">>, <<
        "SELECT " ?AIV_COLUMNS " FROM ",Schema/binary,".ledger WHERE entity_key=$1 AND revision=$2"
    >>,[Source,Revision]),
    {Key,Value}.

delivery_current({postgres,_,{_,Seal}} = State,{Source,Revision,_}) ->
    delivery_transaction(State,fun({postgres,Conn,{Schema,_}}) ->
        #{<<"version">> := Version} = pg_load(Conn,Seal,<<"aiv_by_key">>,pg_latest(Schema),[Source]),
        Version+1 =:= Revision
    end).

%% A slow sender can finish after another process called its delivery unknown,
%% after a person closed it, and after its queue was replaced. If the provider
%% said what the ledger does not have, a person must see it once, whatever
%% became of the delivery. That does not open the decision again. A conclusion
%% is in the ledger and needs nobody. It is kept beside the answers only if one
%% of them names something else.
delivery_finish(Pool,S,Source,Ticket,Owner,Final,Answers) ->
    delivery_kept_ends(Pool,S,Source,Ticket,Owner,Final,Answers,nil).

%% The same after a conclusion from an answer that the queue had kept, with the
%% name of that row. What came of it takes its place in the same statement. It
%% stays only if the program could not say more than the row does. The deadline
%% may have called a person meanwhile, because nobody had concluded. That is
%% over then.
delivery_kept_ends(Pool,S,Source,Ticket,Owner,Final,{concluded,Made},Kept) ->
    delivery_finished(Pool,S,Source,Ticket,Owner,Final,Made,true,Kept,false);
delivery_kept_ends(Pool,S,Source,Ticket,Owner,Final,Answers,Kept) ->
    delivery_finished(Pool,S,Source,Ticket,Owner,Final,Answers -- [kept],false,Kept,lists:member(kept,Answers)).

delivery_finished(Pool,S,Source,Ticket,Owner,Final,Answers,Concluded,Kept,Stays) ->
    {_,Write} = Stored = delivery_write(Pool, <<
        "WITH job AS (UPDATE ",S/binary,".jobs SET state=$6,expires=NULL "
        "WHERE ticket=$1 AND owner=$7 AND (state IN ('sending','unknown') OR ($11::bytea IS NOT NULL AND state='escalated')) "
        "RETURNING ticket,owner,state),"
        "receipt AS (INSERT INTO ",S/binary,".inbox(ticket,owner) SELECT ticket,owner FROM job WHERE state='sent'),"
        "kept AS (UPDATE ",S/binary,".answers SET outcome=NULL,closed=closed OR NOT ($12::boolean OR result=ANY($2)),"
        "definite=definite AND ($12::boolean OR result=ANY($2)) WHERE ticket=$1 AND result=$11::bytea) "
        "INSERT INTO ",S/binary,".answers(ticket,result,answer,definite,outcome,source,revision) "
        "SELECT $1,n.*,$9::bytea,$10::bigint FROM unnest($2::bytea[],$3::bytea[],$4::boolean[],$5::bytea[]) "
        "n(result,answer,definite,outcome) "
        "WHERE NOT $8::boolean OR EXISTS (SELECT FROM ",S/binary,".answers x "
        "WHERE x.ticket=$1 AND x.definite AND x.result<>n.result AND x.result IS DISTINCT FROM $11::bytea) ON CONFLICT DO NOTHING"
    >>,Ticket,Answers,[Final,Owner,Concluded,element(1,Source),element(2,Source),Kept,Stays]),
    case Answers =:= [] orelse Concluded of
        true -> Write();
        false -> delivery_stored(Pool,S,Ticket,Answers,Stored)
    end.

%% While a delivery is open the next pass looks it up again, so a lookup that
%% nobody can read is not worth keeping. If a person has closed it meanwhile
%% nobody asks again, and this reply is the last that there is.
delivery_stray(_,_,_,_,[]) -> ok;
delivery_stray(Pool,S,Source,Ticket,Answers) ->
    delivery_stored(Pool,S,Ticket,Answers,delivery_write(Pool, <<
        "INSERT INTO ",S/binary,".answers(ticket,result,answer,definite,outcome,source,revision) "
        "SELECT $1,n.*,$6::bytea,$7::bigint FROM unnest($2::bytea[],$3::bytea[],$4::boolean[],$5::bytea[]) n "
        "WHERE NOT EXISTS (SELECT FROM ",S/binary,".jobs WHERE ticket=$1 AND state IN ('sending','unknown')) "
        "ON CONFLICT DO NOTHING"
    >>,Ticket,Answers,[element(1,Source),element(2,Source)])).

%% Seal once, so that a second try writes the same rows.
delivery_write(Pool,SQL,Ticket,Answers,More) ->
    Veil = persistent_term:get(delivery_answers),
    Rows = [{Result,
             veiled(Veil,{answer,Ticket,Result},json:encode(delivery_shown(Answer))),Definite,
             case Told of none -> nil; _ -> veiled(Veil,{outcome,Ticket,Result},term_to_binary(Told)) end}
            || {Definite,_,Told} = Answer <- Answers, Result <- [delivery_result(Veil,Ticket,Answer)]],
    {[element(1,Row) || Row <- Rows],
     fun() -> pg_query(Pool,SQL,[Ticket | [[element(I,Row) || Row <- Rows] || I <- [1,2,3,4]]] ++ More) end}.

%% Two answers are the same if the review would show the same: the program's
%% record if there is one, and the provider's reply if there is none. So the
%% name of an answer is a keyed digest of that whole record, or of the status
%% and the whole body. A reply that was cut off equals no other.
delivery_result(_,_,{_,{reply,{_,cut}},_}) -> crypto:strong_rand_bytes(32);
delivery_result(Veil,Ticket,{_,What,_}) ->
    seal_index(Veil,<<"aiv/result/1">>,[Ticket |
        case What of
            {record,Next,_} -> [<<"record">>,iolist_to_binary(json:encode(Next))];
            {reply,{Status,_,Hash,_}} -> [<<"reply">>,integer_to_binary(Status),Hash]
        end]).

%% A value of more than 256 bytes stays out, and its name says so.
delivery_shown({_,{record,_,Fields},_}) ->
    Short = maps:filter(fun(_,Value) -> iolist_size(json:encode(Value)) =< 256 end,Fields),
    case maps:keys(Fields) -- maps:keys(Short) of
        [] -> #{answer=>Short};
        Long -> #{answer=>Short,omitted=>lists:sort(Long)}
    end;
delivery_shown({_,{reply,{Status,cut}},_}) -> #{reply=>#{status=>Status}};
delivery_shown({_,{reply,{Status,Size,_,hidden}},_}) -> #{reply=>#{status=>Status,bytes=>Size}};
delivery_shown({_,{reply,{Status,Size,_,Text}},_}) -> #{reply=>#{status=>Status,bytes=>Size,body=>Text}}.

%% Name what a person has to look at, once for each answer that nobody has
%% closed. The only values that leave are those of an answer that the ledger
%% does not have. They count as shown once the report is out. A pass whose
%% queue was replaced has no review. What it learned is in the next one's.
%% Money that may have moved comes before a call that never left. The report
%% says how many entries it left out, and closing the first ones brings them.
%% A record that is newer than this pass's scan has its place in the queue, and
%% an answer has one of its own, for a queue that never knew its delivery.
delivery_review(State,{_,_,_,Epoch},Pool,S,Sources) ->
    #{rows := Listed} = tx(Pool,fun(Queue) -> fence(Queue,S,Epoch), pg_query(Queue, <<
        "WITH open AS (SELECT ticket,state FROM ",S/binary,".jobs WHERE state IN ",(among(states(listed)))/binary," "
        "UNION ALL SELECT ticket,state FROM ",S/binary,".closed WHERE state='unread') "
        "SELECT coalesce(o.state='dead' AND j.asked IS NULL,false) AS deferred,"
        "ticket,coalesce(o.state,'escalated'),a.result,a.answer,coalesce(j.source,c.source,a.source),"
        "coalesce(j.revision,c.revision,a.revision),count(*) OVER () FROM open o FULL JOIN ",(waiting(S))/binary," a USING(ticket) "
        "LEFT JOIN ",S/binary,".jobs j USING(ticket) LEFT JOIN ",S/binary,".closed c USING(ticket) "
        "ORDER BY deferred,a.result IS NULL,coalesce(o.state,'')='dead',ticket,a.result LIMIT 32"
    >>,[]) end),
    %% A dead job awaiting its first check still counts in 'more'.
    Rows = [Row || [false|Row] <- Listed],
    Named = fun(Ticket,Place) ->
        {Source,Revision,_} = maps:get(Ticket,Sources,Place),
        Read = fun() -> delivery_reading(State,fun(Ledger) -> element(1,delivery_at(Source,Revision,Ledger)) end) end,
        case delivery_kept(Read) of kept -> #{}; Key -> #{key=>Key} end
    end,
    Report = #{review=>[maps:merge(delivery_answer(Ticket,Result,Answer),
                 (Named(Ticket,{Source,Revision,#{}}))#{state=>Name,ticket=>binary:encode_hex(Ticket,lowercase)})
               || [Ticket,Name,Result,Answer,Source,Revision,_] <- Rows],
      told=>fun() -> told(Pool,S,[[Ticket,Result] || [Ticket,_,Result|_] <- Rows, Result =/= nil]) end},
    case Listed of
        [[_,_,_,_,_,_,_,All]|_] when All > length(Rows) -> Report#{more=>All-length(Rows)};
        _ -> Report
    end.

delivery_answer(_,_,nil) -> #{};
delivery_answer(Ticket,Result,Answer) ->
    case unveiled(persistent_term:get(delivery_answers),{answer,Ticket,Result},Answer) of
        %% The queue has another dispatch key by now. The ticket still names it.
        error -> #{answer=>null};
        Plain -> json:decode(Plain)
    end.
