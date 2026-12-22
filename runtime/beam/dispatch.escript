#!/usr/bin/env escript
%% The Kit appends the checked ledger shape, catalog guard and storage host.
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).

%% A project with [dispatch] packages the code below with its checked program
%% and the approved call. Every other command runs without application code.
-ifndef(AIV_DELIVERY).
main(Args) -> dispatch_main(Args).

%% Only authenticated transaction frames reach this parser. The write host
%% already checked the complete record before committing it.
parse(Bytes) ->
    #{<<"value">> := Value} = Command = json:decode(Bytes),
    true = is_map(Value),
    {write,Command}.

delivery_start() -> ok.
-endif.

dispatch_main([Space, Selector, Destination | Args]) ->
    process_flag(sensitive, true),
    ok = logger:set_primary_config(level, none),
    try
        Ns = pg_namespace(Space),
        Schema = <<"aiv_events_",Ns/binary>>,
        {_, _, Env, Service} = aiv_storage(),
        Seal = pg_keys(Ns, aiv_storage()),
        <<Key:32/binary>> = binary:decode_hex(list_to_binary(os:getenv("AIV_DISPATCH_KEY"))),
        true = Key =/= binary:decode_hex(list_to_binary(os:getenv(Env))),
        Names = [list_to_binary(Name) || Name <- [Selector,Destination]],
        {Selection,Proof} = selection(Ns,Key,Names),
        true = os:unsetenv(Env),
        true = os:unsetenv("AIV_DISPATCH_KEY"),
        ok = delivery_start(),
        Report = case Args of
            ["install", Role, History] ->
                Admin = pg_connect("AIV_ADMIN_DATABASE_URL"),
                true = os:unsetenv("AIV_ADMIN_DATABASE_URL"),
                install(Admin,Ns,Seal,Schema,Service,list_to_binary(Role),Proof,History,Names,Selection);
            _ ->
                Source = pg_options("AIV_DATABASE_URL"),
                Sink = pg_options("AIV_DISPATCH_DATABASE_URL"),
                true = endpoint(Source) =:= endpoint(Sink),
                Reader = pg_connect("AIV_DATABASE_URL"),
                Writer = pg_connect("AIV_DISPATCH_DATABASE_URL"),
                true = os:unsetenv("AIV_DATABASE_URL"),
                true = os:unsetenv("AIV_DISPATCH_DATABASE_URL"),
                Sender = proplists:get_value(username,Sink),
                check_queue(Writer,Schema,Service,Sender,Proof),
                execute(Args,Reader,Ns,Seal,Selection,Writer,Schema)
        end,
        %% The inbox has no outcome. Its report keeps the original counters.
        Shown = case Destination of
            "inbox" -> maps:without([sending,refused,unknown,escalated],Report);
            _ -> Report
        end,
        ok = file:write(standard_io,[json:encode(Shown#{ok=>true}),$\n])
    catch
        throw:{refused,Why} -> ok = file:write(standard_io,json:encode(#{refused=>Why})), halt(65);
        _:_ -> halt(74)
    end.

%% Dispatch identity survives a ledger key or cipher change. Never mix the
%% deduplication key with a frame key or persist either in SQL. An external
%% destination is part of the identity of its queue. Each tag has its own call,
%% and a ticket belongs to one of them.
selection(Ns,Key,[Selector,Calls]) ->
    [Field, Tags] = binary:split(Selector, <<"=">>),
    Routes = [{Tag,[<<"aiv/inbox/1">>,0,Ns,0,aiv_shape(),0,Field,0,Tag,0 |
                    case Call of <<"inbox">> -> []; _ -> [<<"aiv/call/1">>,0,Call,0] end]}
              || {Tag,Call} <- lists:zip(binary:split(Tags,<<",">>,[global]),binary:split(Calls,<<",">>,[global]))],
    Proof = crypto:mac(hmac,sha256,Key,[[Scope || {_,Scope} <- Routes],<<"binding">>]),
    {{Field,maps:from_list(Routes),Key},Proof}.

%% The host names each conclusion after its ticket and what it is about.
delivery_id(Ticket,Kind) ->
    binary:encode_hex(crypto:hash(sha256,[<<"aiv/delivery/1">>,0,atom_to_binary(Kind),0,Ticket]),lowercase).

%% shortcut: one walk over the ledger has ten minutes, read in parts when a history needs more.
walk(Pool,Fun) ->
    {ok,Result} = pg_transaction(Pool,Fun,[{timeout,600000}]),
    Result.

endpoint(Options) ->
    [proplists:get_value(Field,Options) || Field <- [hostname,port,database]].

%% This login must have neither ledger access nor rights to other inboxes.
restricted(Conn,Schema,Service,Sender) ->
    true = Sender =/= Service,
    #{rows := [[true]]} = pg_query(Conn, <<
        "SELECT a.rolcanlogin AND NOT (a.rolsuper OR a.rolbypassrls OR a.rolcreatedb OR "
        "a.rolcreaterole OR a.rolreplication OR has_database_privilege(a.oid,current_database(),'CREATE')) "
        "AND has_database_privilege(a.oid,current_database(),'TEMP') "
        "AND NOT EXISTS (SELECT FROM pg_auth_members WHERE a.oid IN (member,roleid)) "
        "AND NOT EXISTS (SELECT FROM pg_namespace n WHERE n.nspname !~ '^pg_(toast_)?temp_' AND "
        "(n.nspowner=a.oid OR has_schema_privilege(a.oid,n.oid,'CREATE') OR "
        "(n.nspname ~ '^aiv_(tx|events)_' AND n.nspname<>$2 AND has_schema_privilege(a.oid,n.oid,'USAGE')))) "
        "AND NOT EXISTS (SELECT FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace "
        "WHERE c.relpersistence<>'t' AND n.nspname NOT IN ('pg_catalog','information_schema','pg_toast',$2) "
        "AND (c.relowner=a.oid OR (c.relkind IN ('r','p','v','m','f') AND "
        "(has_table_privilege(a.oid,c.oid,'SELECT,INSERT,UPDATE,DELETE,TRUNCATE,REFERENCES,TRIGGER,MAINTAIN') "
        "OR has_any_column_privilege(a.oid,c.oid,'SELECT,INSERT,UPDATE,REFERENCES'))))) "
        "AND NOT EXISTS (SELECT FROM pg_proc p JOIN pg_namespace n ON p.pronamespace=n.oid "
        "WHERE n.nspname NOT IN ('pg_catalog','information_schema') AND (p.proowner=a.oid OR "
        "(p.prosecdef AND has_schema_privilege(a.oid,n.oid,'USAGE') "
        "AND has_function_privilege(a.oid,p.oid,'EXECUTE')))) "
        "FROM pg_roles a WHERE a.rolname=$1"
    >>,[Sender,Schema]),
    ok.

%% One scan at a time. The connection gives up on a statement after five
%% seconds, and another pass can read a long history for longer. So ask again
%% until the time of the walk is over.
lock(Queue,S) ->
    case pg_query(Queue,<<"SELECT pg_try_advisory_xact_lock(1095325204,hashtext($1))">>,[S]) of
        #{rows := [[true]]} -> ok;
        _ -> timer:sleep(200), lock(Queue,S)
    end.

install(Admin,Ns,Seal,S,Service,Sender,Proof,History,[Selector,Calls],Selection) ->
    walk(Admin, fun(Conn) ->
        Ledger = pg_schema(Ns),
        pg_query(Conn,<<"LOCK TABLE ",Ledger/binary,".contract IN ACCESS SHARE MODE">>,[]),
        pg_audit(Conn,Ns),
        Owner = pg_contract(Conn,Ledger,Seal,<<"read committed">>),
        #{rows := [[Owner]]} = pg_query(Conn,
            <<"SELECT pg_get_userbyid(nspowner)::text FROM pg_namespace WHERE nspname=$1">>,[Ledger]),
        true = Owner =/= Sender,
        restricted(Conn,S,Service,Sender),
        Role = <<$",Sender/binary,$">>,
        %% One namespace has one immutable selector. A queue for other calls
        %% takes the place of the one that is there, once nothing in it is open.
        Past = case Calls of
            <<"inbox">> -> [];
            _ -> replace(Conn,Ns,Ledger,Seal,S,{Sender,Proof},History,Selection)
        end,
        lists:foreach(fun(SQL) -> pg_query(Conn,SQL,[]) end, [
            <<"CREATE SCHEMA ",S/binary>>,
            <<"REVOKE ALL ON SCHEMA ",S/binary," FROM PUBLIC">>,
            <<"CREATE TABLE ",S/binary,".binding("
              "singleton boolean PRIMARY KEY CHECK(singleton),sender name NOT NULL,proof bytea NOT NULL,"
              "selector text NOT NULL,calls text NOT NULL)">>,
            <<"CREATE TABLE ",S/binary,".jobs("
              "ticket bytea PRIMARY KEY CHECK(octet_length(ticket)=32),"
              "state text NOT NULL DEFAULT 'pending' CHECK(state IN "
              "('pending','active','sending','sent','refused','unknown','escalated','cancelled','dead')),"
              "attempt smallint NOT NULL DEFAULT 0 CHECK(attempt BETWEEN 0 AND 3),"
              "owner bytea, expires timestamptz,"
              "CHECK((state IN ('active','sending'))=(expires IS NOT NULL)),"
              "CHECK(owner IS NULL OR octet_length(owner)=16))">>,
            <<"CREATE INDEX ON ",S/binary,".jobs(state,ticket) WHERE state IN ('pending','active')">>,
            <<"CREATE TABLE ",S/binary,".ownership("
              "ticket bytea REFERENCES ",S/binary,".jobs(ticket),attempt smallint NOT NULL,"
              "owner bytea NOT NULL CHECK(octet_length(owner)=16),started timestamptz NOT NULL DEFAULT clock_timestamp(),"
              "PRIMARY KEY(ticket,attempt),UNIQUE(ticket,owner))">>,
            <<"CREATE TABLE ",S/binary,".inbox("
              "ticket bytea PRIMARY KEY,owner bytea NOT NULL,received timestamptz NOT NULL DEFAULT clock_timestamp(),"
              "FOREIGN KEY(ticket,owner) REFERENCES ",S/binary,".ownership(ticket,owner))">>,
            <<"REVOKE ALL ON ALL TABLES IN SCHEMA ",S/binary," FROM PUBLIC">>,
            <<"GRANT USAGE ON SCHEMA ",S/binary," TO ",Role/binary>>,
            <<"GRANT SELECT ON ALL TABLES IN SCHEMA ",S/binary," TO ",Role/binary>>,
            <<"GRANT INSERT(ticket), UPDATE(state,attempt,owner,expires) ON ",S/binary,".jobs TO ",Role/binary>>,
            <<"GRANT INSERT(ticket,attempt,owner) ON ",S/binary,".ownership TO ",Role/binary>>,
            <<"GRANT INSERT(ticket,owner) ON ",S/binary,".inbox TO ",Role/binary>>
        ]),
        pg_query(Conn,<<"INSERT INTO ",S/binary,".binding VALUES(true,$1,$2,$3,$4)">>,[Sender,Proof,Selector,Calls]),
        pg_audit(Conn,Ns),
        case History of
            "all" -> #{installed=>true};
            "new" ->
                [pg_query(Conn,<<"INSERT INTO ",S/binary,".jobs(ticket,state) "
                                 "SELECT t,'cancelled' FROM unnest($1::bytea[]) t">>,[Part]) || Part <- parts(Past)],
                #{installed=>true,skipped=>length(Past)}
        end
    end).

%% A new queue gives old commits new tickets, and a provider would take them
%% for new requests. Return those tickets, and the installation closes them. A
%% transaction that commits later is not in this snapshot and stays eligible.
%% A delivery without an end would be forgotten. Refuse to replace it, or to
%% begin without it, and name it.
replace(Conn,Ns,Ledger,Seal,S,Binding,History,Selection) ->
    {Former,Jobs} = former(Conn,Ns,S,Binding,Selection),
    {Last,Begun,Past} = survey(Conn,Ledger,Seal,[Selection|Former],Jobs),
    Named = maps:from_list(Begun),
    Known = [begin
        Base = #{state=>State,ticket=>binary:encode_hex(Ticket,lowercase)},
        case Named of #{Ticket := Key} -> Base#{key=>Key}; _ -> Base end
    end || {Ticket,State} <- maps:to_list(Jobs)],
    %% An operator closed the cancelled ones. With --include-history the operator
    %% also answers for what no queue remembers: the new queue sends what waits.
    %% It has no call for a removed tag.
    Closed = case Former of
        [] -> #{};
        _ -> maps:from_keys([Ticket || Part <- parts([T || {_,Asked,_} <- Last, T <- Asked]),
                 #{rows := Rows} <- [pg_query(Conn,<<"SELECT ticket FROM ",S/binary,".jobs "
                     "WHERE state='cancelled' AND ticket=ANY($1)">>,[Part])], [Ticket] <- Rows],closed)
    end,
    Open = Known ++ [#{key=>Key,state=>State} || {Key,Asked,State} <- Last,
                     History =:= "new" orelse State =:= removed,
                     not lists:any(fun(T) -> is_map_key(T,Jobs) orelse is_map_key(T,Closed) end,Asked)],
    case Open of
        [] when Former =:= [] -> Past;
        [] -> pg_query(Conn,<<"DROP SCHEMA ",S/binary," CASCADE">>,[]), Past;
        _ -> throw({refused,#{open=>length(Open),deliveries=>lists:sublist(Open,32)}})
    end.

%% One statement takes a bounded number of values.
parts([]) -> [];
parts(List) ->
    {Part,Rest} = lists:split(min(4096,length(List)),List),
    [Part|parts(Rest)].

%% The queue that is there, under a lock that no sender can pass. It can only
%% mark a request before the lock, and then the mark is here to read. In these
%% states bytes may have left the host, and nobody has closed the delivery.
former(Conn,Ns,S,Binding,{_,_,Key}) ->
    case pg_query(Conn,<<"SELECT to_regclass($1::text) IS NULL">>,[<<S/binary,".jobs">>]) of
        #{rows := [[true]]} -> {[],#{}};
        _ ->
            pg_query(Conn,<<"LOCK TABLE ",S/binary,".jobs IN ACCESS EXCLUSIVE MODE">>,[]),
            #{rows := [[Sender,Proof,Selector,Calls]]} = pg_query(Conn,
                <<"SELECT sender::text,proof,selector,calls FROM ",S/binary,".binding WHERE singleton">>,[]),
            %% The same queue again would only lose its receipts.
            true = {Sender,Proof} =/= Binding andalso Calls =/= <<"inbox">>,
            #{rows := Rows} = pg_query(Conn,
                <<"SELECT ticket,state FROM ",S/binary,".jobs WHERE state IN ('sending','unknown','escalated')">>,[]),
            {Selection,_} = selection(Ns,Key,[Selector,Calls]),
            {[Selection],maps:from_list([{Ticket,State} || [Ticket,State] <- Rows])}
    end.

%% Read every record to its last revision and return those that are not
%% settled, with the tickets of the last request. A record that still asks for
%% a call waits. If the revision is the queue's own note that nobody knows the
%% outcome, it is unknown. The ledger says so even after somebody dropped the
%% queue. Also name the record of each open job, and list the tickets that the
%% new queue gives to the past.
survey(Conn,Ledger,Seal,[New|_] = Selections,Jobs) ->
    Keep = fun({_,_,State} = Last,Open) when State =/= settled -> [Last|Open]; (_,Open) -> Open end,
    put(aiv_survey,{none,[],[],[]}),
    pg_cursor(Conn,Ledger),
    _ = pg_walk(Conn,Seal,fun(_,#{<<"id">> := Id,<<"key">> := Key} = Command,Bytes) ->
        {Last,Open,Begun,Past} = get(aiv_survey),
        {Before,Rest} = case Last of
            {Key,Asked,_} -> {Asked,Open};
            _ -> {[],Keep(Last,Open)}
        end,
        Mine = [Ticket || {ok,Ticket} <- [selected(New,Command,Bytes)]],
        Asks = lists:usort([Ticket || Each <- Selections, {ok,Ticket} <- [selected(Each,Command,Bytes)]]),
        Now = case {Asks,Mine} of
            {[],_} ->
                Lost = lists:member(Id,[delivery_id(Ticket,unknown) || Ticket <- Before]),
                {Key,Before,case Lost of true -> unknown; false -> settled end};
            {_,[]} -> {Key,Asks,removed};
            _ -> {Key,Asks,waiting}
        end,
        Found = [{Ticket,Key} || Ticket <- Asks, is_map_key(Ticket,Jobs)],
        put(aiv_survey,{Now,Rest,Found ++ Begun,Mine ++ Past}),
        ok
    end),
    {Last,Open,Begun,Past} = erase(aiv_survey),
    {Keep(Last,Open),Begun,Past}.

selected({Field,Routes,Key},#{<<"value">>:=Value},Bytes) ->
    case maps:find(maps:get(Field,Value),Routes) of
        {ok,Scope} -> {ok,crypto:mac(hmac,sha256,Key,[Scope,<<"event">>,0,Bytes])};
        error -> false
    end.

check_queue(Pool,S,Service,Sender,Proof) ->
    tx(Pool,fun(Conn) ->
        restricted(Conn,S,Service,Sender),
        #{rows := [[Sender,Sender,Sender,Proof,true]]} = pg_query(Conn, <<
            "SELECT current_user::text,session_user::text,sender::text,proof,"
            "current_setting('synchronous_commit')='on' AND "
            "NOT has_schema_privilege($1::name,$2::text,'USAGE') AND "
            "(SELECT count(*)=4 AND bool_and(c.relpersistence='p' AND c.relowner=n.nspowner "
            " AND NOT c.relrowsecurity AND NOT c.relhasrules "
            " AND NOT EXISTS (SELECT FROM pg_trigger t WHERE t.tgrelid=c.oid AND NOT t.tgisinternal) "
            " AND NOT has_table_privilege(c.oid,'DELETE,TRUNCATE,TRIGGER,REFERENCES,MAINTAIN') "
            " AND (c.relname='jobs' OR NOT has_any_column_privilege(c.oid,'UPDATE')) "
            " AND (c.relname<>'binding' OR NOT has_any_column_privilege(c.oid,'INSERT'))) "
            " FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace "
            " WHERE n.nspname=$2 AND c.relkind='r') "
            "FROM ",S/binary,".binding WHERE singleton"
        >>,[Service,S]),
        ok
    end).

-ifdef(AIV_DELIVERY).
-define(DELIVER(Reader,Ns,Seal,Writer,S,Workers,Limit,Open,Seen),
        delivery({postgres,Reader,{pg_schema(Ns),Seal}},Writer,S,Workers,Limit,Open,Seen)).
-define(STEPS(Source,Command,Ticket,Tag), delivery_steps(Source,Command,Ticket,Tag)).
-define(OPEN(Queue,S,Report), Report#{open=>delivery_open(Queue,S)}).
-else.
-define(STEPS(Source,Command,Ticket,Tag), <<>>).
-define(DELIVER(Reader,Ns,Seal,Writer,S,Workers,Limit,Open,Seen),
        begin _ = {Open,Seen}, supervise(Writer,S,Workers,Limit,#{claims=>0,worker_failures=>0}) end).
-define(OPEN(Queue,S,Report), Report).
-endif.

execute(["status"],Reader,Ns,Seal,Selection,Writer,S) ->
    reconcile(Reader,Ns,Seal,Selection,Writer,S,status);
execute(["cancel",Hex],Reader,Ns,Seal,_,Writer,S) ->
    tx(Reader,fun(Conn) -> pg_start(Conn,Ns,{pg_schema(Ns),Seal}) end),
    <<Ticket:32/binary>> = binary:decode_hex(list_to_binary(Hex)),
    #{num_rows:=N} = pg_query(Writer, <<
        "UPDATE ",S/binary,".jobs SET state='cancelled',expires=NULL "
        "WHERE ticket=$1 AND state IN ('pending','active','unknown','escalated')"
    >>,[Ticket]),
    #{cancelled=>N =:= 1};
execute([Action,Capacity,Concurrency],Reader,Ns,Seal,Selection,Writer,S) ->
    Limit = list_to_integer(Capacity),
    Workers = list_to_integer(Concurrency),
    Look = fun(Left) -> reconcile(Reader,Ns,Seal,Selection,Writer,S,Left) end,
    Act = fun(Open,Left,Seen) ->
        case Action of
            "stage" -> #{};
            "deliver" -> ?DELIVER(Reader,Ns,Seal,Writer,S,Workers,Left,Open,Seen)
        end
    end,
    maps:merge(rounds(Look,Act,Limit,[],#{}),status(Writer,S)).

%% An answer can commit the next request of a sequence. Go round again until
%% none did. A follow-up takes the place of the request that led to it, so the
%% limit still counts decisions. No ticket is tried twice in a pass.
rounds(Look,Act,Left,Seen,Before) ->
    Scan = Look(Left),
    Done = Act(maps:get(open,Scan,[]),Left,Seen),
    Sum = fun(Key,Map) ->
        case Map of #{Key := N} -> Map#{Key := N + maps:get(Key,Before,0)}; _ -> Map end
    end,
    Report = lists:foldl(Sum,maps:merge(maps:remove(open,Scan),Done),[staged,claims,worker_failures]),
    case Report of
        #{followed := N, seen := Next} when N > 0 ->
            rounds(Look,Act,Left - maps:get(claims,Done) + N,Next,Report);
        _ -> maps:without([followed,seen],Report)
    end.

%% The committed frame itself is the durable pending fact. A crash between
%% commit and this scan cannot lose work. A discarded scan publishes no jobs.
%% Scan a complete snapshot before exposing any new ticket. Only keyed opaque
%% identifiers ever enter the temporary table, with a fixed 16-frame cursor.
reconcile(Reader,Ns,Seal,Selection,Writer,S,Limit) ->
    walk(Writer,fun(Queue) ->
        lock(Queue,S),
        pg_query(Queue,<<"CREATE TEMP TABLE aiv_selection("
                         "ticket bytea PRIMARY KEY,source bytea,revision bigint,steps bytea) ON COMMIT DROP">>,[]),
        {Field,_,_} = Selection,
        %% One round trip for many rows. A long history has thousands.
        Flush = fun() ->
            {_,Rows} = put(aiv_selection,{0,[]}),
            Columns = [[element(I,Row) || Row <- Rows] || I <- [1,2,3,4]],
            pg_query(Queue,<<"INSERT INTO pg_temp.aiv_selection SELECT * FROM "
                             "unnest($1::bytea[],$2::bytea[],$3::bigint[],$4::bytea[])">>,Columns)
        end,
        put(aiv_selection,{0,[]}),
        Read = walk(Reader,fun(Conn) ->
            Schema = pg_schema(Ns),
            pg_start(Conn,Ns,{Schema,Seal}),
            pg_cursor(Conn,Schema),
            Count = pg_walk(Conn,Seal,fun(_,Command,Bytes) ->
                case selected(Selection,Command,Bytes) of
                    {ok,Ticket} ->
                        [_,Source,Revision] = seal_metadata(Seal,Command),
                        #{<<"value">> := #{Field := Tag}} = Command,
                        _ = Tag,
                        {N,Rows} = get(aiv_selection),
                        put(aiv_selection,{N+1,[{Ticket,Source,Revision,?STEPS(Source,Command,Ticket,Tag)}|Rows]}),
                        N < 4095 orelse Flush(),
                        ok;
                    false -> ok
                end
            end),
            pg_count(Conn,Schema,Count)
        end),
        Flush(),
        reconcile_queue(Queue,S,Read,Limit)
    end).

%% Both an idle replay and an explicit inspection must reject equal totals
%% with the wrong owner, including a real owner from an earlier attempt.
receipt_pairs(S) ->
    <<"NOT EXISTS(SELECT 1 FROM ",S/binary,".jobs j FULL JOIN ",S/binary,".inbox i USING(ticket) "
      "LEFT JOIN ",S/binary,".ownership o ON (o.ticket,o.attempt,o.owner)=(j.ticket,j.attempt,j.owner) "
      "WHERE (j.state='sent') IS DISTINCT FROM (i.ticket IS NOT NULL) "
      "OR (i.ticket IS NOT NULL AND (j.owner IS DISTINCT FROM i.owner OR o.ticket IS NULL)))">>.

%% Status uses the same authenticated selection but never stages a job, sweeps
%% an expired lease or retrieves a ticket. One statement observes queue state
%% while a concurrent worker may still be completing a delivery.
reconcile_queue(Queue,S,Read,status) ->
    #{rows := [[true,true,true,Matched,Existing,Pending,Active,Expired,Sent,Cancelled,Dead,Retries,
                Sending,Refused,Unknown,Escalated]]} =
        pg_query(Queue, <<
            "WITH trail AS (SELECT ticket,count(*) n,min(attempt) lo,max(attempt) hi "
            "FROM ",S/binary,".ownership GROUP BY ticket) "
            "SELECT NOT EXISTS(SELECT ticket FROM ",S/binary,".jobs EXCEPT SELECT ticket FROM pg_temp.aiv_selection),",
            (receipt_pairs(S))/binary,","
            "NOT EXISTS(SELECT 1 FROM ",S/binary,".jobs j LEFT JOIN trail t USING(ticket) "
            "LEFT JOIN ",S/binary,".ownership o ON o.ticket=j.ticket AND o.attempt=j.attempt "
            "WHERE coalesce(t.n,0)<>j.attempt OR t.lo<>1 OR t.hi<>j.attempt "
            "OR j.owner IS DISTINCT FROM o.owner OR (j.state NOT IN ('pending','cancelled') AND j.attempt=0) "
            "OR (j.state='dead' AND j.attempt<>3) OR (j.state='pending' AND j.attempt=3)),"
            "(SELECT count(*) FROM pg_temp.aiv_selection),count(*),"
            "count(*) FILTER(WHERE state='pending'),count(*) FILTER(WHERE state='active'),"
            "count(*) FILTER(WHERE state='active' AND expires<=statement_timestamp()),"
            "count(*) FILTER(WHERE state='sent'),count(*) FILTER(WHERE state='cancelled'),"
            "count(*) FILTER(WHERE state='dead'),coalesce(sum(greatest(attempt-1,0)),0),"
            "count(*) FILTER(WHERE state='sending'),count(*) FILTER(WHERE state='refused'),"
            "count(*) FILTER(WHERE state='unknown'),count(*) FILTER(WHERE state='escalated') "
            "FROM ",S/binary,".jobs"
        >>,[]),
    #{scanned=>Read,matched=>Matched,backlog=>Matched-Existing,pending=>Pending,
      active=>Active,expired=>Expired,sent=>Sent,cancelled=>Cancelled,dead=>Dead,retries=>Retries,
      sending=>Sending,refused=>Refused,unknown=>Unknown,escalated=>Escalated};
%% Counterpart to replay deduplication. Never dispatch orphaned jobs
%% after restoring an older or inconsistent source database.
reconcile_queue(Queue,S,Read,Limit) ->
        #{rows := [[true,true,Matched,Available,Existing]]} = pg_query(Queue, <<
            "SELECT NOT EXISTS(SELECT ticket FROM ",S/binary,".jobs EXCEPT SELECT ticket FROM pg_temp.aiv_selection),",
            (receipt_pairs(S))/binary,","
            "(SELECT count(*) FROM pg_temp.aiv_selection),"
            "greatest($1::bigint-count(*) FILTER(WHERE state IN ('pending','active')),0),count(*) "
            "FROM ",S/binary,".jobs"
        >>,[Limit]),
        #{num_rows := Added} = pg_query(Queue, <<
            "INSERT INTO ",S/binary,".jobs(ticket) SELECT ticket FROM pg_temp.aiv_selection a "
            "WHERE NOT EXISTS (SELECT FROM ",S/binary,".jobs b WHERE b.ticket=a.ticket) "
            "ORDER BY ticket LIMIT $1"
        >>,[Available]),
        ?OPEN(Queue,S,#{scanned=>Read,matched=>Matched,staged=>Added,backlog=>Matched-Existing-Added}).

status(Pool,S) ->
    #{rows := [[Pending,Active,Sent,Cancelled,Dead,Sending,Refused,Unknown,Escalated,Sent,true]]} = pg_query(Pool, <<
        "SELECT count(*) FILTER(WHERE state='pending'),count(*) FILTER(WHERE state='active'),"
        "count(*) FILTER(WHERE state='sent'),count(*) FILTER(WHERE state='cancelled'),"
        "count(*) FILTER(WHERE state='dead'),count(*) FILTER(WHERE state='sending'),"
        "count(*) FILTER(WHERE state='refused'),count(*) FILTER(WHERE state='unknown'),"
        "count(*) FILTER(WHERE state='escalated'),(SELECT count(*) FROM ",S/binary,".inbox),",
        (receipt_pairs(S))/binary," "
        "FROM ",S/binary,".jobs"
    >>,[]),
    #{rows := Tickets} = pg_query(Pool, <<
        "SELECT encode(ticket,'hex') FROM ",S/binary,".jobs "
        "WHERE state IN ('pending','active') ORDER BY ticket LIMIT 32"
    >>,[]),
    #{pending=>Pending,active=>Active,sent=>Sent,cancelled=>Cancelled,dead=>Dead,
      sending=>Sending,refused=>Refused,unknown=>Unknown,escalated=>Escalated,
      tickets=>[Id || [Id] <- Tickets]}.
