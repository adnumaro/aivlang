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

%% Work on the open tickets of one scan. An answer can commit the next request
%% of a sequence, so go round until none did. The ledger is read once in a
%% pass: a follow-up is staged from its own revision, and a page costs the same
%% behind any history. It takes the place of the request that led to it, so the
%% limit still counts decisions. No ticket is tried twice in a pass.
delivery(State,Selection,Pool,S,Workers,Limit,Open) ->
    %% Fail the pass before it claims work for a service that may not commit.
    ok = delivery_transaction(State,fun(_) -> ok end),
    {_,_,Dispatch,_} = Selection,
    persistent_term:put(delivery_answers,crypto:mac(hmac,sha256,Dispatch,<<"aiv/answer/1">>)),
    Sources = maps:from_list([{Ticket,{Source,Revision,binary_to_term(Steps)}}
                              || [Ticket,Source,Revision,Steps] <- Open]),
    delivery_rounds(State,Selection,Pool,S,Workers,Limit,Sources,#{},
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
        {#{<<"value">> := #{?AIV_FIELD := Tag}} = Command,Bytes} = pg_original(Seal,Row),
        {ok,Ticket} = selected(Selection,Command,Bytes),
        {Ticket,{Source,Revision,delivery_count(Tag,Steps)},commit(Ns,Key,Bytes),Parent,Source,Revision}
    end) || {Parent,{Source,Revision,Steps}} <- Next],
    walk(Pool,fun(Queue) ->
        lock(Queue,S),
        fence(Queue,S,Epoch),
        pg_query(Queue, <<
            "INSERT INTO ",S/binary,".jobs(ticket,commit,root,source,revision,state) "
            "SELECT n.ticket,n.commit,p.root,n.source,n.revision,"
            "CASE WHEN p.root IN (SELECT root FROM ",S/binary,".closed) THEN 'cancelled' ELSE 'pending' END "
            "FROM unnest($1::bytea[],$2::bytea[],$3::bytea[],$4::bytea[],$5::bigint[]) "
            "n(ticket,commit,parent,source,revision) "
            "JOIN ",S/binary,".jobs p ON p.ticket=n.parent ON CONFLICT DO NOTHING"
        >>,[[element(I,Each) || Each <- Read] || I <- [1,3,4,5,6]])
    end),
    #{Ticket => Follow || {Ticket,Follow,_,_,_,_} <- Read}.

delivery_round(State,Pool,S,Workers,Limit,Sources,Before) ->
    {Sent,Report} = delivery_send(State,Pool,S,Sources,Workers,Limit,maps:keys(Sources),{[],Before}),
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
    Found = lists:map(fun([Ticket,Owner,Late]) ->
        case delivery_kept(fun() -> delivery_resolve(State,Pool,S,maps:get(Ticket,Sources),Ticket,Owner,Late) end) of
            %% The deadline also ends a delivery whose conclusion nobody can compute.
            kept when Late -> delivery_finish(Pool,S,Ticket,Owner,<<"escalated">>,none), none;
            kept -> none;
            Next -> {Ticket,Next}
        end
    end,Unknown),
    {[Each || {_,Next} = Each <- Sent ++ Found, Next =/= none],Report}.

%% Whatever goes wrong with one delivery stays with it. It keeps its state for
%% the next pass, and the deadline ends it. A broken connection fails the next
%% statement of the pass itself.
delivery_kept(Fun) -> try Fun() catch _:_ -> kept end.

%% Runs beside the temporary selection. Only this pass can find the frames.
delivery_open(Queue,S) ->
    #{rows := Rows} = pg_query(Queue, <<
        "SELECT a.ticket,a.source,a.revision,a.steps FROM pg_temp.aiv_selection a "
        "JOIN ",S/binary,".jobs j USING(ticket) WHERE j.state NOT IN ('sent','refused','cancelled')"
    >>,[]),
    Rows.

%% Each pass tries a ticket once. A peer that is down cannot use up the three
%% attempts in a single run.
delivery_send(_,_,_,_,_,0,_,Done) -> Done;
delivery_send(_,_,_,_,_,_,[],Done) -> Done;
delivery_send(State,Pool,S,Sources,Workers,Budget,Tickets,{Next,Report} = Done) ->
    {Lease,_} = delivery_policy(),
    case claim(Pool,S,min(Workers,Budget),<<"ticket=ANY($2) AND ">>,[Tickets],Lease) of
        [] -> Done;
        Leases ->
            Watch = [begin
                Source = maps:get(Ticket,Sources),
                {Pid,Ref} = spawn_monitor(fun() ->
                    process_flag(sensitive,true),
                    exit({delivered,delivery_one(State,Pool,S,Source,Ticket,Owner)})
                end),
                {Pid,Ref,Ticket,Owner}
            end || {Ticket,Owner} <- Leases],
            Results = [{element(3,Worker),delivery_join(Pool,S,Worker)} || Worker <- Watch],
            #{claims := Claims, worker_failures := Failed} = Report,
            delivery_send(State,Pool,S,Sources,Workers,Budget-length(Leases),
                          Tickets -- [Ticket || {Ticket,_} <- Leases],
                          {[{Ticket,After} || {Ticket,{ok,After}} <- Results] ++ Next,
                           Report#{claims:=Claims+length(Leases),
                                   worker_failures:=Failed+length([failed || {_,failed} <- Results])}})
    end.

%% The client bounds the call and the database bounds each statement.
%% Release only succeeds before the mark. After it the lease has to expire.
delivery_join(Pool,S,{Pid,Ref,Ticket,Owner}) ->
    receive
        {'DOWN',Ref,process,Pid,{delivered,Next}} -> {ok,Next};
        {'DOWN',Ref,process,Pid,_} -> _ = release(Pool,S,Ticket,Owner), failed
    end.

%% Send a commit only while it is still the current revision of its record. The
%% program settles the current record, so an answer to an older request would
%% be applied to a decision that no longer holds. Return the revision that asks
%% for the next call, or none.
delivery_one(State,Pool,S,Source,Ticket,Owner) ->
    {Key,Value} = delivery_load(State,Source),
    Route = maps:get(?AIV_FIELD,Value),
    {Lease,_} = delivery_policy(),
    %% Check again under the last permission. Connecting can take a while.
    Mark = fun() ->
        delivery_current(State,Source) andalso delivery_mark(Pool,S,Ticket,Owner,Lease)
    end,
    {Outcome,Heard} = case delivery_current(State,Source) of
        true -> delivery_call({Route,send},Ticket,Value,Mark);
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
            {Final,Next,Answer} = case delivery_told(State,Ticket,Kind,Key,{Route,send},Outcome,Source) of
                %% Nobody could read the reply, if there was one. A person may.
                {committed,_} when Kind =:= unknown -> {<<"unknown">>,none,delivery_reply(Heard)};
                {duplicate,unknown} when Kind =:= unknown -> {<<"unknown">>,none,delivery_reply(Heard)};
                {committed,After} -> {delivery_state(Kind),After,none};
                {duplicate,Known} -> {delivery_state(Known),none,none};
                {late,unread} -> {delivery_late(Kind),none,delivery_reply(Heard)};
                {late,Made} -> {delivery_late(Kind),none,Made};
                unchanged when Kind =:= unknown -> {<<"unknown">>,none,delivery_reply(Heard)};
                %% The provider answered, and the program did nothing with it or
                %% something that cannot be kept. This is not finished.
                _ -> {<<"escalated">>,none,delivery_reply(Heard)}
            end,
            delivery_finish(Pool,S,Ticket,Owner,Final,Answer),
            Next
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
    Finish = fun(Final) -> delivery_finish(Pool,S,Ticket,Owner,Final,none), none end,
    case delivery_conclude(State,Ticket,unknown,Key,{Route,send},{unknown,interrupted,[]},Source) of
        {duplicate,Known} when Known =/= unknown -> Finish(delivery_state(Known));
        Noted when Noted =:= rejected; Noted =:= full -> Finish(<<"escalated">>);
        _ ->
            case delivery_lookup(State,Ticket,Key,{Route,lookup},Source) of
                {settled,Kind,Next} -> Finish(delivery_state(Kind)), Next;
                {late,Answer} -> delivery_finish(Pool,S,Ticket,Owner,delivery_late(lookup),Answer), none;
                {rejected,Answer} -> delivery_finish(Pool,S,Ticket,Owner,<<"escalated">>,Answer), none;
                {open,Answer} when Late -> delivery_finish(Pool,S,Ticket,Owner,<<"escalated">>,Answer), none;
                {open,Answer} -> delivery_stray(Pool,S,Ticket,Answer), none
            end
    end.

%% A lookup settles a delivery only with a declared response from which the
%% program concludes something new. Its own Unknown proves nothing.
delivery_lookup(State,Ticket,Key,Role,Source) ->
    case delivery_target(Role) of
        none -> {open,none};
        _ ->
            {_,_,Asked} = delivery_transaction(State,fun(Ledger) ->
                {_,Note} = delivery_concluded(Ticket,Key,Ledger),
                delivery_decision(Source,Note,Key,Ledger)
            end),
            {Told,Heard} = delivery_call(Role,Ticket,Asked,fun() -> true end),
            case Told of
                Outcome when element(1,Outcome) =:= answered; element(1,Outcome) =:= refused ->
                    case delivery_told(State,Ticket,lookup,Key,Role,Outcome,Source) of
                        {committed,Next} -> {settled,lookup,Next};
                        {late,unread} -> {late,delivery_reply(Heard)};
                        {late,Answer} -> {late,Answer};
                        {duplicate,Known} -> {settled,Known,none};
                        unchanged -> {open,none};
                        _ -> {rejected,delivery_reply(Heard)}
                    end;
                _ -> {open,delivery_reply(Heard)}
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
        _ -> {{unsent,denied},none}
    end.

delivery_reply(none) -> none;
delivery_reply(Heard) -> {reply,Heard}.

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
%% one that somebody else reached, and adds nothing.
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
            {Known,_} -> {duplicate,Known}
        end
    end).

%% Let the program settle the record that its decision still holds. The entry
%% votes on the result, and the ledger keeps it under the id of the conclusion.
delivery_commit(Id,Key,Version,Value,Role,Outcome,Steps,Ledger) ->
    Shape = aiv_schema(),
    Record = decode_record(Shape,Value),
    Command = delivery_signed(#{<<"id">> => Id,<<"key">> => Key,<<"version">> => Version},Ledger),
    case delivery_settled(Shape,Value,Command,Role,Record,Outcome,Steps) of
        {ok,{Asks,#{<<"value">> := Next} = Whole,Bytes}} ->
            {Entry,Arguments} = delivery_vote(Key,decode_record(Shape,Next),Record),
            case delivery_apply(Entry,Arguments,fun delivery_verdict/1) of
                {ok,commit} ->
                    _ = persist(Bytes,Whole,Ledger),
                    {postgres,_,{_,Seal}} = Ledger,
                    [_,Source,Revision] = seal_metadata(Seal,Whole),
                    {committed,case Asks of
                        true -> {Source,Revision,Steps};
                        false -> none
                    end};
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
%% Among them is the reference that a person needs. A value of more than 256
%% bytes stays out. Without such a record the reply itself has to do. A lookup
%% counts only if the program concludes something from it. That a provider does
%% not find the charge proves nothing, and a refused call did nothing.
delivery_made(refused,_,_,_,_) -> {late,none};
delivery_made(unknown,_,_,_,_) -> {late,unread};
delivery_made(_,Key,Role,Value,Outcome) ->
    Shape = aiv_schema(),
    Prior = decode_record(Shape,Value),
    case delivery_apply(delivery_settle(Role),[Prior,Outcome],fun(Result) -> web_encode(Shape,Result) end) of
        {ok,Value} -> unchanged;
        {ok,Next} ->
            {Entry,Arguments} = delivery_vote(Key,decode_record(Shape,Next),Prior),
            case delivery_apply(Entry,Arguments,fun delivery_verdict/1) of
                {ok,commit} ->
                    Changed = fun(Name,New) ->
                        maps:get(Name,Value) =/= New andalso iolist_size(json:encode(New)) =< 256
                    end,
                    {late,{record,Next,maps:filter(Changed,Next)}};
                lost -> exit(lost);
                _ -> {late,unread}
            end;
        lost -> exit(lost);
        _ -> {late,unread}
    end.

%% The conclusion of a ticket, and the revision of the note that its outcome is
%% unknown. Everybody asks in this order. The first question takes the lock of
%% the record, and nobody who waits for it holds a lock that the other needs.
delivery_concluded(Ticket,Key,Ledger) ->
    Find = fun(Kind) -> delivery_known(delivery_id(Ticket,Kind),Key,Ledger) end,
    Found = [{Kind,Find(Kind)} || Kind <- [answered,refused,lookup,full,unsent]],
    {case [Kind || {Kind,Revision} <- Found, Revision =/= none] of [Kind|_] -> Kind; [] -> none end,Find(unknown)}.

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
delivery_steps(Source,#{<<"id">> := Id},Ticket,Tag) ->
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

%% A conclusion is useful only if the ledger can keep it. Encode the command
%% here, where a failure belongs to this delivery alone. A frame takes 40 bytes
%% of its limit for itself, see seal_pack.
delivery_next(Shape,Value,Command,Result,Steps) ->
    Whole = fun(Asks,Next) ->
        All = Command#{<<"value">> => Next},
        Bytes = iolist_to_binary(json:encode(All)),
        case byte_size(Bytes) =< ?MAX_FRAME - 40 of
            true -> {Asks,All,Bytes};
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

%% The revision in which the queue recorded this conclusion. Nobody else's
%% revision counts.
delivery_known(Id,Key,Ledger) ->
    case prior(Id,Key,Ledger) of
        none -> none;
        #{<<"key">> := Key,<<"version">> := Version} = Command ->
            Signed = delivery_signed(maps:remove(<<"actor">>,Command),Ledger),
            Signed = Command,
            Version+1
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

%% A conclusion asks at most three children, and each may take ten seconds.
delivery_transaction({postgres,Pool,Storage},Fun) ->
    {ok,Result} = pg_transaction(Pool,fun(Conn) ->
        pg_authorize(Conn,Storage),
        ok = delivery_enabled(Conn,element(1,Storage)),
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
%% became of the delivery. That does not open the decision again. An answer is
%% {record,Next,Fields}, {reply,Heard} or none.
delivery_finish(Pool,S,Ticket,Owner,<<"sent">>,_) ->
    pg_query(Pool, <<
        "WITH completed AS (UPDATE ",S/binary,".jobs SET state='sent',expires=NULL "
        "WHERE ticket=$1 AND owner=$2 AND state IN ('sending','unknown') RETURNING ticket,owner) "
        "INSERT INTO ",S/binary,".inbox(ticket,owner) SELECT * FROM completed"
    >>,[Ticket,Owner]);
delivery_finish(Pool,S,Ticket,Owner,Final,Answer) ->
    {Result,Sealed} = delivery_seal(Ticket,Answer),
    pg_query(Pool, <<
        "WITH job AS (UPDATE ",S/binary,".jobs SET state=$3,expires=NULL "
        "WHERE ticket=$1 AND owner=$2 AND state IN ('sending','unknown')) "
        "INSERT INTO ",S/binary,".answers(ticket,result,answer) SELECT $1::bytea,$4::bytea,$5::bytea "
        "WHERE $4::bytea IS NOT NULL ON CONFLICT DO NOTHING"
    >>,[Ticket,Owner,Final,Result,Sealed]).

%% While a delivery is open the next pass looks it up again, so a lookup that
%% nobody can read is not worth keeping. If a person has closed it meanwhile
%% nobody asks again, and this reply is the last that there is.
delivery_stray(_,_,_,none) -> ok;
delivery_stray(Pool,S,Ticket,Answer) ->
    {Result,Sealed} = delivery_seal(Ticket,Answer),
    pg_query(Pool, <<
        "INSERT INTO ",S/binary,".answers(ticket,result,answer) SELECT $1::bytea,$2::bytea,$3::bytea "
        "WHERE NOT EXISTS (SELECT FROM ",S/binary,".jobs WHERE ticket=$1 AND state IN ('sending','unknown')) "
        "ON CONFLICT DO NOTHING"
    >>,[Ticket,Result,Sealed]).

%% Two answers are the same if the review would show the same: the program's
%% record if there is one, and the provider's reply if there is none. So the
%% name of an answer is a keyed digest of that whole record, or of the status
%% and the whole body. A reply that was cut off equals no other.
delivery_result(Ticket,What) ->
    crypto:mac(hmac,sha256,persistent_term:get(delivery_answers),[<<"aiv/result/1">>,0,Ticket,What]).

%% The queue's tables hold no value in plain text. The key comes from the
%% dispatch key, so a new storage key does not make an answer unreadable.
delivery_seal(_,none) -> {nil,nil};
delivery_seal(Ticket,Answer) ->
    {Result,Shown} = case Answer of
        {record,Next,Fields} -> {delivery_result(Ticket,[<<"record">>,0,json:encode(Next)]),#{answer=>Fields}};
        {reply,{Status,cut}} -> {crypto:strong_rand_bytes(32),#{reply=>#{status=>Status}}};
        {reply,{Status,Size,Hash,Text}} ->
            Reply = #{status=>Status,bytes=>Size},
            {delivery_result(Ticket,[<<"reply">>,0,integer_to_binary(Status),0,Hash]),
             #{reply=>case Text of hidden -> Reply; _ -> Reply#{body=>Text} end}}
    end,
    Nonce = crypto:strong_rand_bytes(12),
    {Body,Tag} = crypto:crypto_one_time_aead(aes_256_gcm,persistent_term:get(delivery_answers),Nonce,
                                              iolist_to_binary(json:encode(Shown)),Ticket,true),
    {Result,<<Nonce/binary,Tag/binary,Body/binary>>}.

delivery_answer(Ticket,<<Nonce:12/binary,Tag:16/binary,Text/binary>>) ->
    case crypto:crypto_one_time_aead(aes_256_gcm,persistent_term:get(delivery_answers),Nonce,Text,Ticket,Tag,false) of
        %% The queue has another dispatch key by now. The ticket still names it.
        error -> #{answer=>null};
        Plain -> json:decode(Plain)
    end;
delivery_answer(_,nil) -> #{}.

%% Name the records that a person may have to look at, once for each answer that
%% nobody has closed. The only values that leave are those of an answer that the
%% ledger does not have. They count as shown once the report is out. A pass
%% whose queue was replaced has no review. What it learned is in the next one's.
%% An answer has no record if somebody dropped its queue by hand. One whose
%% record is newer than this pass's scan is for the next pass. A delivery that
%% ended in the ledger needs nobody, whatever was heard before.
delivery_review(State,{_,_,_,Epoch},Pool,S,Sources) ->
    #{rows := Rows} = tx(Pool,fun(Queue) -> fence(Queue,S,Epoch), pg_query(Queue, <<
        "WITH open AS (SELECT ticket,state FROM ",S/binary,".jobs "
        "WHERE state IN ('unknown','escalated','dead') AND ticket=ANY($1) "
        "UNION ALL SELECT ticket,state FROM ",S/binary,".closed WHERE state='unread') "
        "SELECT ticket,coalesce(o.state,'escalated'),a.result,a.answer FROM open o "
        "FULL JOIN (SELECT * FROM ",S/binary,".answers w WHERE NOT closed AND NOT EXISTS (SELECT FROM ",
        S/binary,".jobs j WHERE j.ticket=w.ticket AND (j.state IN ('sent','refused') OR j.ticket<>ALL($1))) "
        "AND NOT EXISTS (SELECT FROM ",S/binary,".closed c WHERE c.ticket=w.ticket AND c.ticket<>ALL($1))) a USING(ticket) "
        "ORDER BY ticket,a.result LIMIT 32"
    >>,[maps:keys(Sources)]) end),
    #{review=>[begin
        Key = case Sources of
            #{Ticket := Source} -> #{key=>element(1,delivery_load(State,Source))};
            _ -> #{}
        end,
        maps:merge(delivery_answer(Ticket,Answer),Key#{state=>Name,ticket=>binary:encode_hex(Ticket,lowercase)})
     end || [Ticket,Name,_,Answer] <- Rows],
     told=>fun() -> told(Pool,S,[[Ticket,Result] || [Ticket,_,Result,_] <- Rows, Result =/= nil]) end}.
