#!/usr/bin/env escript
%% The Kit appends the checked ledger shape, catalog guard and storage host.
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).

%% A project with a queue packages the code below with its checked program
%% and the approved call. Every other command runs without application code.
-ifndef(AIV_DELIVERY).
main(Args) -> dispatch_main(Args).

%% The write host has checked the complete record before it committed it.
stored(_) -> ok.

delivery_start() -> ok.
-endif.

dispatch_main([Space, Selector, Destination | Args]) ->
    process_flag(sensitive, true),
    ok = logger:set_primary_config(level, none),
    try
        Ns = pg_namespace(Space),
        Schema = <<"aiv_events_",Ns/binary>>,
        Service = aiv_role(),
        <<Key:32/binary>> = binary:decode_hex(list_to_binary(os:getenv("AIV_DISPATCH_KEY"))),
        true = Key =/= seal_root(Ns),
        Names = [list_to_binary(Name) || Name <- [Selector,Destination]],
        {Choice,Proof} = selection(Ns,Key,Names),
        true = os:unsetenv("AIV_DISPATCH_KEY"),
        Former = [Old || Hex <- [os:getenv("AIV_DISPATCH_PREVIOUS_KEY")], Hex =/= false,
                         <<Old:32/binary>> <- [binary:decode_hex(list_to_binary(Hex))]],
        true = os:unsetenv("AIV_DISPATCH_PREVIOUS_KEY"),
        ok = delivery_start(),
        %% Open the ledger with the login of this command, and then forget the root.
        Unlock = fun(Pool) ->
            {_,Own} = pg_unlock(Pool,Ns),
            ok = seal_forget(),
            Own
        end,
        Outcome = case Args of
            ["install", Role, History, Unread] ->
                Admin = pg_connect("AIV_ADMIN_DATABASE_URL"),
                true = os:unsetenv("AIV_ADMIN_DATABASE_URL"),
                Seal = Unlock(Admin),
                install(Admin,Ns,Seal,Schema,Service,list_to_binary(Role),Proof,{History,Unread},Names,Choice,[Key|Former]);
            _ ->
                Source = pg_options("AIV_DATABASE_URL"),
                Sink = pg_options("AIV_DISPATCH_DATABASE_URL"),
                true = endpoint(Source) =:= endpoint(Sink),
                Reader = pg_connect("AIV_DATABASE_URL"),
                Writer = pg_connect("AIV_DISPATCH_DATABASE_URL"),
                true = os:unsetenv("AIV_DATABASE_URL"),
                true = os:unsetenv("AIV_DISPATCH_DATABASE_URL"),
                Seal = Unlock(Reader),
                Sender = proplists:get_value(username,Sink),
                Epoch = check_queue(Writer,Schema,Service,Sender,Proof,Destination),
                Selection = setelement(4,Choice,Epoch),
                execute(Args,Reader,Ns,Seal,Selection,Writer,Schema)
        end,
        {After,Report} = case maps:take(told,Outcome) of
            error -> {fun() -> ok end,Outcome};
            Both -> Both
        end,
        %% The inbox has no outcome. Its report keeps the original counters.
        Shown = case Destination of
            "inbox" -> maps:without([sending,refused,unknown,escalated],Report);
            _ -> Report
        end,
        ok = file:write(standard_io,[json:encode(Shown#{ok=>true}),$\n]),
        %% The Kit shows a report only if this process ends well.
        ok = After()
    catch
        throw:{refused,Why} -> ok = file:write(standard_io,json:encode(#{refused=>Why})), halt(65);
        throw:{aiv_refused,Why} -> seal_stops(seal_refusal(Why,Space));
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
    {{Field,maps:from_list(Routes),Key,none},Proof}.

%% The host names each conclusion after its ticket and what it is about.
delivery_id(Ticket,Kind) ->
    binary:encode_hex(crypto:hash(sha256,[<<"aiv/delivery/1">>,0,atom_to_binary(Kind),0,Ticket]),lowercase).

%% A ticket names a request: this commit, by this call, for this tag. An
%% operator closes a decision, and that has to outlive the calls and the tags of
%% a project. So a commit also has a name that depends on nothing but the key.
%% Both come from the head of the version alone. It is another one for each
%% version, and it stays as it is when the fields are destroyed.
commit(Ns,Key,[Head,_]) -> crypto:mac(hmac,sha256,Key,[<<"aiv/commit/1">>,0,Ns,0,Head]).

%% Says which key a queue has, whatever its project was.
mark(Ns,Key) -> crypto:mac(hmac,sha256,Key,[<<"aiv/queue/1">>,0,Ns]).

%% The id of a revision that the queue wrote, or none. A person can choose the
%% id of a conclusion, and that does not make it one. Every revision of a guarded
%% service names its author, and the label of the queue belongs to no person.
%% Without a guard no revision has an author, and nobody can tell.
concludes(Ns,#{<<"id">> := Id,<<"key">> := Key} = Command) ->
    Queue = author(Ns,Key),
    case Command of
        #{<<"actor">> := Actor} when Actor =/= Queue -> none;
        _ -> Id
    end.

author(Ns,Key) -> binary:encode_hex(crypto:hash(sha256,[<<"aiv/access/2/queue">>,0,Ns,0,Key]),lowercase).

%% Which decision a commit belongs to. A person's commit starts one. What the
%% queue writes about a request continues it, whatever is written in between,
%% and so does the next request of a sequence. After the note that an outcome
%% is unknown, people may edit the record as long as they leave the tag alone,
%% and it is still the same decision. The root is the ticket of its first
%% request, or the one that a closed delivery had when it was closed. The walk
%% brings the revisions of a record in order.
lineage(Ns,{Field,_,_,_} = Selection,Closed,Name,
        #{<<"key">> := Record,<<"value">> := Value} = Command,Texts) ->
    Id = concludes(Ns,Command),
    {Known,Noted} = case get(aiv_lineage) of {Record,Before,Note} -> {Before,Note}; _ -> {#{},none} end,
    Tag = maps:get(Field,Value),
    {Old,From,Next} = case {Closed,Known,Noted} of
        {#{Name := {Ticket,First}},_,_} -> {[Ticket],First,none};
        {_,#{Id := {First,unknown}},_} -> {[],First,{First,Tag}};
        {_,#{Id := {First,_}},_} -> {[],First,none};
        {_,_,{First,Tag}} -> {[],First,Noted};
        _ -> {[],none,none}
    end,
    Mine = [Ticket || {ok,Ticket} <- [selected(Selection,Command,Texts)]],
    Root = case From of none -> hd(Mine ++ [none]); _ -> From end,
    put(aiv_lineage,{Record,maps:merge(Known,
        #{delivery_id(Ticket,Kind) => {Root,Kind} || Ticket <- Old ++ Mine,
          Kind <- [answered,refused,lookup,full,unsent,unknown]}),Next}),
    {Root,Mine}.

%% The queue that this pass checked is still the one that is installed. The
%% transaction keeps it so until it ends. A pass that sleeps through an
%% installation would write its tickets into the next queue.
fence(_,_,none) -> ok;
fence(Queue,S,Epoch) ->
    #{rows := [[Epoch]]} = pg_query(Queue,<<"SELECT epoch FROM ",S/binary,".binding WHERE singleton">>,[]),
    ok.

%% What each state of a delivery means for a person: whether a review lists it,
%% whether another queue would lose it, and whether --cancel ends it. Whatever
%% is listed or lost has to have an end. A request that may leave at this
%% moment gets one when its lease is over.
states() -> [
    {<<"pending">>,   hidden, kept, closes},
    {<<"active">>,    hidden, kept, closes},
    {<<"sending">>,   hidden, lost, later},
    {<<"sent">>,      hidden, kept, final},
    {<<"refused">>,   hidden, kept, final},
    {<<"unknown">>,   listed, lost, closes},
    {<<"escalated">>, listed, lost, closes},
    {<<"cancelled">>, hidden, kept, final},
    {<<"dead">>,      listed, kept, closes}].

states(What) -> [State || {State,Review,Queue,Person} <- states(), lists:member(What,[Review,Queue,Person])].
among(States) -> iolist_to_binary(["(",lists:join(",",[["'",State,"'"] || State <- States]),")"]).

%% The answers that wait for a person, whatever became of the delivery. The
%% ledger settles one that it has. So an answer to a delivery that ended there
%% waits only if the provider said two different things about it. A reply that
%% nobody can read is not definite, and a conclusion takes its place.
waiting(S) ->
    <<"(SELECT w.* FROM ",S/binary,".answers w WHERE NOT w.closed AND NOT EXISTS ("
      "SELECT FROM ",S/binary,".jobs j WHERE j.ticket=w.ticket AND j.state IN ('sent','refused') AND NOT "
      "(w.definite AND EXISTS (SELECT FROM ",S/binary,".answers x WHERE x.ticket=w.ticket AND x.definite "
      "AND x.result<>w.result))))">>.

%% The queue's tables hold no value in plain text. The keys come from the
%% dispatch key, so a new storage key does not make an answer unreadable.
veil(Ns,Key) ->
    [Seals,Index] = [seal_mac(Key,[<<"aiv/answer/1">>,Use]) || Use <- [<<"seal">>,<<"name">>]],
    #{scope => seal_scope([<<"queue">>,Ns]), number => 1, seals => #{1 => seal_key(Seals)}, index => Index}.

%% A value opens only in the namespace, the column and the row for which it was sealed.
veiled(Veil,{Column,Ticket,Result},Text) -> seal_row(Veil,atom_to_binary(Column),[Ticket,Result],Text).
unveiled(Veil,{Column,Ticket,Result},Sealed) -> seal_row_open(Veil,atom_to_binary(Column),[Ticket,Result],Sealed).

%% A review has shown these answers. A person closes what they have seen, so
%% an answer counts as shown only once its report is written.
told(_,_,[]) -> ok;
told(Pool,S,Answers) ->
    pg_query(Pool,<<"UPDATE ",S/binary,".answers a SET shown=true FROM unnest($1::bytea[],$2::bytea[]) t(ticket,result) "
                    "WHERE a.ticket=t.ticket AND a.result=t.result">>,
             [[Ticket || [Ticket,_] <- Answers],[Result || [_,Result] <- Answers]]),
    ok.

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

install(Admin,Ns,Seal,S,Service,Sender,Proof,Mode,[Selector,Calls],Selection,[Key|_] = Keys) ->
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
        {Past,Closed,Answers,Unread} = case Calls of
            <<"inbox">> -> {[],[],[],[]};
            _ -> replace(Conn,Ns,Ledger,Seal,S,{Sender,Proof},Mode,Selection,Keys)
        end,
        lists:foreach(fun(SQL) -> pg_query(Conn,SQL,[]) end, [
            <<"CREATE SCHEMA ",S/binary>>,
            <<"REVOKE ALL ON SCHEMA ",S/binary," FROM PUBLIC">>,
            <<"CREATE TABLE ",S/binary,".binding("
              "singleton boolean PRIMARY KEY CHECK(singleton),sender name NOT NULL,proof bytea NOT NULL,"
              "selector text NOT NULL,mark bytea NOT NULL,epoch bytea NOT NULL)">>,
            <<"CREATE TABLE ",S/binary,".jobs("
              "ticket bytea PRIMARY KEY CHECK(octet_length(ticket)=32),"
              "state text NOT NULL DEFAULT 'pending' CHECK(state IN ",(among([State || {State,_,_,_} <- states()]))/binary,"),"
              "attempt smallint NOT NULL DEFAULT 0 CHECK(attempt BETWEEN 0 AND 3),"
              "owner bytea, expires timestamptz, asked timestamptz,"
              "commit bytea, root bytea, source bytea, revision bigint,"
              "CHECK((state IN ('active','sending'))=(expires IS NOT NULL)),"
              "CHECK(owner IS NULL OR octet_length(owner)=16))">>,
            <<"CREATE INDEX ON ",S/binary,".jobs(state,ticket) WHERE state IN ('pending','active')">>,
            <<"CREATE TABLE ",S/binary,".ownership("
              "ticket bytea REFERENCES ",S/binary,".jobs(ticket),attempt smallint NOT NULL,"
              "owner bytea NOT NULL CHECK(octet_length(owner)=16),started timestamptz NOT NULL DEFAULT clock_timestamp(),"
              "PRIMARY KEY(ticket,attempt),UNIQUE(ticket,owner))">>,
            <<"CREATE TABLE ",S/binary,".inbox("
              "ticket bytea PRIMARY KEY,owner bytea NOT NULL,received timestamptz NOT NULL DEFAULT clock_timestamp(),"
              "FOREIGN KEY(ticket,owner) REFERENCES ",S/binary,".ownership(ticket,owner))">> |
            %% What an operator closed, and what the installation could not read.
            %% Every later queue takes these rows over, and nothing of them is
            %% sent. Beside them stands each answer that the ledger does not
            %% have. The result names what the program makes of it, so the same
            %% answer has one row, whoever brings it.
            [SQL || Calls =/= <<"inbox">>, SQL <- [
                <<"CREATE TABLE ",S/binary,".closed("
                  "ticket bytea PRIMARY KEY,root bytea NOT NULL,commit bytea NOT NULL,"
                  "source bytea NOT NULL,revision bigint NOT NULL,"
                  "state text NOT NULL DEFAULT 'closed' CHECK(state IN ('closed','unread')))">>,
                <<"CREATE TABLE ",S/binary,".answers("
                  "ticket bytea NOT NULL,result bytea NOT NULL,answer bytea NOT NULL,"
                  "shown boolean NOT NULL DEFAULT false,closed boolean NOT NULL DEFAULT false,"
                  "definite boolean NOT NULL,source bytea NOT NULL,revision bigint NOT NULL,outcome bytea,"
                  "PRIMARY KEY(ticket,result))">>]]
        ]),
        lists:foreach(fun(SQL) -> pg_query(Conn,SQL,[]) end, [
            <<"REVOKE ALL ON ALL TABLES IN SCHEMA ",S/binary," FROM PUBLIC">>,
            <<"GRANT USAGE ON SCHEMA ",S/binary," TO ",Role/binary>>,
            <<"GRANT SELECT ON ALL TABLES IN SCHEMA ",S/binary," TO ",Role/binary>>,
            <<"GRANT INSERT(ticket,commit,root,source,revision,state), UPDATE(state,attempt,owner,expires,asked) ON ",
              S/binary,".jobs TO ",Role/binary>>,
            <<"GRANT INSERT(ticket,attempt,owner) ON ",S/binary,".ownership TO ",Role/binary>>,
            <<"GRANT INSERT(ticket,owner) ON ",S/binary,".inbox TO ",Role/binary>> |
            [SQL || Calls =/= <<"inbox">>, SQL <- [
                <<"GRANT INSERT(ticket,root,commit,source,revision), UPDATE(state) ON ",S/binary,".closed TO ",Role/binary>>,
                <<"GRANT INSERT(ticket,result,answer,definite,outcome,source,revision), UPDATE(shown,closed,definite,outcome) ON ",S/binary,".answers TO ",Role/binary>>]]
        ]),
        pg_query(Conn,<<"INSERT INTO ",S/binary,".binding VALUES(true,$1,$2,$3,$4,$5)">>,
                 [Sender,Proof,Selector,mark(Ns,Key),crypto:strong_rand_bytes(16)]),
        pg_audit(Conn,Ns),
        _ = [pg_query(Conn,<<"INSERT INTO ",S/binary,".jobs(ticket,state) "
                             "SELECT t,'cancelled' FROM unnest($1::bytea[]) t">>,[Part]) || Part <- parts(4096,Past)],
        _ = [pg_query(Conn,<<"INSERT INTO ",S/binary,".closed(ticket,root,commit,source,revision,state) "
                             "SELECT * FROM unnest($1::bytea[],$2::bytea[],$3::bytea[],$4::bytea[],$5::bigint[],$6::text[])">>,
                      columns(6,Part)) || Part <- parts(4096,Closed)],
        _ = [pg_query(Conn,<<"INSERT INTO ",S/binary,".answers(ticket,result,answer,shown,closed,definite,source,revision) SELECT * FROM "
                             "unnest($1::bytea[],$2::bytea[],$3::bytea[],$4::boolean[],$5::boolean[],$6::boolean[],$7::bytea[],$8::bigint[])">>,
                      columns(8,Part)) || Part <- parts(512,Answers)],
        case {Calls,Unread} of
            {<<"inbox">>,_} -> #{installed=>true};
            {_,[]} -> #{installed=>true,skipped=>length(Past)};
            _ -> #{installed=>true,skipped=>length(Past),unread=>length(Unread),review=>lists:sublist(Unread,32)}
        end
    end).

%% A new queue gives old commits new tickets, and a provider would take them
%% for new requests. Return the tickets that begin closed: a commit that is not
%% the last of its record asks for nothing any more, and what an operator closed
%% stays closed. A transaction that commits later is not in this snapshot and
%% stays eligible. Also return the closed deliveries themselves, under the new
%% key. A delivery without an end would be forgotten. Refuse to replace it, or
%% to begin without it, and name it.
replace(Conn,Ns,Ledger,Seal,S,Binding,{History,Unread},Selection,Keys) ->
    {Former,Rows,Answers} = former(Conn,Ns,S,Binding,Keys),
    {Last,Found,Past,Read} = survey(Conn,Ns,Ledger,Seal,Selection,Former,Rows),
    Refuse = fun(Why,Open) -> throw({refused,#{Why=>length(Open),deliveries=>lists:sublist(Open,32)}}) end,
    Show = fun(Name,Ticket,State) ->
        One = #{state=>State,ticket=>binary:encode_hex(Ticket,lowercase)},
        case Found of #{Name := {Key,_}} -> One#{key=>Key}; _ -> One end
    end,
    %% With both keys at hand an answer moves to the new one, so that the next
    %% review can still show it.
    [New|_] = Keys,
    Moved = fun([Ticket,Result,Answer|Marks] = Row) ->
        case Former of
            {Old,_,_} when is_binary(Old), Old =/= New ->
                case unveiled(veil(Ns,Old),{answer,Ticket,Result},Answer) of
                    error -> Row;
                    Text -> [Ticket,Result,veiled(veil(Ns,New),{answer,Ticket,Result},Text)|Marks]
                end;
            _ -> Row
        end
    end,
    Keep = fun({Name,[Ticket,Root|_]},State) ->
        #{Name := {_,Place}} = Found, [Ticket,Root | Place ++ [State]]
    end,
    {Closed,Told,Left} = case Former of
        {foreign,_,_} ->
            %% Without its key nobody can verify what this queue says about a
            %% delivery. Only a conclusion in the ledger speaks for itself.
            %% Everything else counts as open, also what waits and what somebody
            %% closed. The way through without the key leaves all of it to a
            %% person and sends nothing.
            Rest = [Row || {_,[Ticket|_]} = Row <- Rows, not is_map_key(Ticket,Read)],
            Open = [Show(Name,Ticket,unread) || {Name,[Ticket|_]} <- Rest] ++
                   [#{key=>Key,state=>unread,ticket=>binary:encode_hex(Ticket,lowercase)} || {Key,_,[Ticket|_]} <- Last],
            Open =:= [] orelse Unread =:= "review" orelse Refuse(unread,Open),
            %% What cannot be named cannot be left to anybody.
            Nameless = [Show(Name,Ticket,unread) || {Name,[Ticket|_]} <- Rest, not is_map_key(Name,Found)],
            Nameless =:= [] orelse Refuse(nameless,Nameless),
            {[Keep(Row,<<"unread">>) || Row <- Rest] ++
             [[Ticket,Ticket | Place ++ [<<"unread">>]] || {_,_,[Ticket|Place]} <- Last],
             %% Nobody can check what was shown. Show it again.
             [[Ticket,Result,Answer,false,false|Marks] || [Ticket,Result,Answer,_,_|Marks] <- Answers,
                                                             lists:any(fun({_,[One|_]}) -> One =:= Ticket end,Rest)],Open};
        _ ->
            %% With --include-history the operator answers for what no queue
            %% remembers, and the new queue sends what waits. It has no call for
            %% a removed tag.
            Open = [Show(Name,Ticket,case State of <<"unread">> -> escalated; <<"disputed">> -> escalated; _ -> binary_to_atom(State) end)
                    || {Name,[Ticket,_,_,_,_,State]} <- Rows, State =/= <<"closed">>] ++
                   [#{key=>Key,state=>State} || {Key,State,_} <- Last, History =:= "new" orelse State =:= removed],
            Open =:= [] orelse Refuse(open,Open),
            %% The ledger is the one that the closed deliveries came from.
            {[Keep(Row,<<"closed">>) || Row <- Rows],[Moved(Row) || Row <- Answers],[]}
    end,
    Former =:= none orelse pg_query(Conn,<<"DROP SCHEMA ",S/binary," CASCADE">>,[]),
    {Past,Closed,Told,Left}.

%% One statement takes a bounded number of values and bytes.
parts(Most,List) -> parts(Most,List,length(List)).
parts(_,[],_) -> [];
parts(Most,List,Left) when Left =< Most -> [List];
parts(Most,List,Left) ->
    {Part,Rest} = lists:split(Most,List),
    [Part|parts(Most,Rest,Left-Most)].

columns(Count,Rows) -> [[lists:nth(I,Row) || Row <- Rows] || I <- lists:seq(1,Count)].

%% So does one result. What a person closed stays for ever, so read it in parts.
%% The first column puts the rows in order, and no two rows share it.
pages(Conn,SQL,Params) -> pages(Conn,SQL,Params,<<>>).
pages(Conn,SQL,Params,After) ->
    Last = integer_to_binary(length(Params)+1),
    #{rows := Rows} = pg_query(Conn,<<"SELECT * FROM (",SQL/binary,") q WHERE at>$",Last/binary," ORDER BY at LIMIT 1024">>,
                               Params ++ [After]),
    Found = [Row || [_|Row] <- Rows],
    case length(Rows) < 1024 of
        true -> Found;
        false -> Found ++ pages(Conn,SQL,Params,hd(lists:last(Rows)))
    end.

%% The queue that is there, under a lock that no sender can pass. It can only
%% mark a request before the lock, and then the mark is here to read. Return
%% each delivery that has no end, or whose end only this queue knows, with a
%% name for its commit. The queue's own key gives the name that survives a new
%% storage key. Without that key the place in the ledger has to do, and then
%% what the queue calls finished counts too. Everybody takes the tables in this
%% order.
former(Conn,Ns,S,Binding,Keys) ->
    case pg_query(Conn,<<"SELECT to_regclass($1::text) IS NULL">>,[<<S/binary,".jobs">>]) of
        #{rows := [[true]]} -> {none,[],[]};
        _ ->
            pg_query(Conn,<<"LOCK TABLE ",S/binary,".binding,",S/binary,".jobs,",S/binary,".closed,",
                            S/binary,".answers IN ACCESS EXCLUSIVE MODE">>,[]),
            #{rows := [[Sender,Proof,Selector,Mark]]} = pg_query(Conn,
                <<"SELECT sender::text,proof,selector,mark FROM ",S/binary,".binding WHERE singleton">>,[]),
            %% The same queue again would only lose its receipts.
            true = {Sender,Proof} =/= Binding,
            [Field,Tags] = binary:split(Selector,<<"=">>),
            Known = [Key || Key <- Keys, mark(Ns,Key) =:= Mark],
            %% A closed delivery has a row in both tables. An answer to it that
            %% nobody has seen goes to the next queue with it. A delivery that
            %% ended in the ledger is open if its answers disagree.
            Rows = pages(Conn, <<
                "SELECT ticket AS at,ticket,root,commit,source,revision,state FROM ",S/binary,".closed "
                "UNION ALL SELECT ticket,ticket,root,commit,source,revision,"
                "CASE WHEN ticket IN (SELECT ticket FROM ",(waiting(S))/binary," w) AND state IN ('sent','refused') "
                "THEN 'disputed' ELSE state END FROM ",S/binary,".jobs j "
                "WHERE (state=ANY($1) OR (state IN ('sent','refused') AND ticket IN (SELECT ticket FROM ",(waiting(S))/binary," w))) "
                "AND NOT EXISTS (SELECT FROM ",S/binary,".closed c WHERE c.ticket=j.ticket)"
            >>,[states(lost) ++ [State || Known =:= [], State <- [<<"sent">>,<<"refused">>]]]),
            %% An answer waits here without a delivery if its host came from an
            %% earlier queue. It goes along like any other. What ended in this
            %% queue stays behind, with the replies that the ledger settled.
            Tickets = #{Ticket => row || [Ticket|_] <- Rows},
            Answers = [lists:droplast(Row) || [Ticket|_] = Row <- pages(Conn, <<
                "SELECT ticket||result AS at,ticket,result,answer,shown,closed,definite,source,revision,"
                "NOT EXISTS (SELECT FROM ",S/binary,".jobs j WHERE j.ticket=a.ticket AND j.state IN ('sent','refused')) "
                "FROM ",S/binary,".answers a"
            >>,[]), lists:last(Row) orelse is_map_key(Ticket,Tickets)],
            %% Without the key such an answer is as unread as a closed delivery.
            Strays = maps:values(#{Ticket => [Ticket,Ticket,nil,Source,Revision,<<"closed">>]
                                   || Known =:= [], [Ticket,_,_,_,_,_,Source,Revision] <- Answers, not is_map_key(Ticket,Tickets)}),
            {{case Known of [] -> foreign; [Key|_] -> Key end,Field,binary:split(Tags,<<",">>,[global])},
             [{case Known of [] -> [Source,Revision]; _ -> Commit end,Row}
              || [_,_,Commit,Source,Revision|_] = Row <- Rows ++ Strays],
             Answers}
    end.

%% Read every record to its last commit and return those that are not settled. A
%% record that still asks for a call waits, unless an operator closed it. If the
%% last commit is the queue's own note that nobody knows the outcome, it is
%% unknown. The ledger says so even after somebody dropped the queue. Also find
%% the record and the place of each delivery of the former queue, list the
%% tickets that begin closed in the new one, and say for which tickets the
%% ledger has a conclusion.
survey(Conn,Ns,Ledger,Seal,{_,_,New,_} = Selection,Former,Rows) ->
    {Key,Field,Tags} = case Former of none -> {New,none,[]}; _ -> Former end,
    Closed = #{Name => {Ticket,Root} || {Name,[Ticket,Root|_]} <- Rows},
    Roots = #{Root => closed || {_,[_,Root,_,_,_,State]} <- Rows, State =:= <<"closed">> orelse State =:= <<"unread">>},
    %% What follows from an open delivery, such as the note about it, is not
    %% another one. Once the ledger has its conclusion, the next request is.
    Family = maps:groups_from_list(fun({_,[_,Root|_]}) -> Root end,fun({_,[Ticket|_]}) -> Ticket end,Rows),
    Listed = fun(Root,Read) -> [] =/= [Ticket || Ticket <- maps:get(Root,Family,[]), not is_map_key(Ticket,Read)] end,
    Names = #{Name => row || {Name,_} <- Rows},
    Tickets = #{Ticket => row || {_,[Ticket|_]} <- Rows},
    Ends = #{delivery_id(Ticket,Kind) => Ticket || {_,[Ticket,_,_,_,_,State]} <- Rows,
             not lists:member(State,[<<"closed">>,<<"unread">>,<<"disputed">>]), Kind <- [answered,refused,lookup]},
    End = fun
        ({Record,_,Mine,{State,Place}},Open,Past) when State =:= waiting; State =:= removed; State =:= unknown ->
            {[{Record,State,Place}|Open],case Key of foreign -> Mine ++ Past; _ -> Past end};
        ({_,_,Mine,{closed,_}},Open,Past) -> {Open,Mine ++ Past};
        (_,Open,Past) -> {Open,Past}
    end,
    put(aiv_survey,{none,[],#{},[],#{}}),
    pg_cursor(Conn,Ledger),
    _ = pg_walk(Conn,Seal,fun(_,#{<<"key">> := Record,<<"value">> := Value} = Command,Texts) ->
        {Last,Open,Found,Past,Read} = get(aiv_survey),
        Id = concludes(Ns,Command),
        [_|At] = seal_metadata(Seal,Command),
        Name = case Key of foreign -> At; _ -> commit(Ns,Key,Texts) end,
        {Root,Mine} = lineage(Ns,Selection,Closed,Name,Command,Texts),
        {Before,{Rest,Over}} = case Last of
            {Record,Asked,Earlier,_} -> {Asked,{Open,Earlier ++ Past}};
            _ -> {[],End(Last,Open,Past)}
        end,
        Asks = Mine =/= [] orelse lists:member(maps:get(Field,Value,none),Tags),
        Ended = case Ends of #{Id := Ticket} -> Read#{Ticket => row}; _ -> Read end,
        Same = is_map_key(Name,Names) orelse Listed(Root,Ended),
        State = if
            is_map_key(Root,Roots) -> closed;
            Same -> settled;
            Asks, Mine =:= [] -> removed;
            Asks -> waiting;
            true ->
                Lost = [delivery_id(Ticket,unknown) || Ticket <- Before, not is_map_key(Ticket,Tickets)],
                case lists:member(Id,Lost) of true -> unknown; false -> settled end
        end,
        Commit = commit(Ns,New,Texts),
        put(aiv_survey,{{Record,case Mine of [] -> Before; _ -> Mine end,Mine,{State,[hd(Mine ++ [Commit]),Commit|At]}},Rest,
                        case Names of #{Name := _} -> Found#{Name => {Record,[Commit|At]}}; _ -> Found end,Over,
                        Ended}),
        ok
    end),
    {Last,Open,Found,Past,Read} = erase(aiv_survey),
    {Rest,Over} = End(Last,Open,Past),
    {Rest,Found,Over,Read}.

selected({Field,Routes,Key,_},#{<<"value">>:=Value},[Head,_]) ->
    case maps:find(maps:get(Field,Value),Routes) of
        {ok,Scope} -> {ok,crypto:mac(hmac,sha256,Key,[Scope,<<"event">>,0,Head])};
        error -> false
    end.

check_queue(Pool,S,Service,Sender,Proof,Destination) ->
    Tables = case Destination of "inbox" -> 4; _ -> 6 end,
    tx(Pool,fun(Conn) ->
        restricted(Conn,S,Service,Sender),
        #{rows := [[Sender,Sender,Sender,Proof,true]]} = pg_query(Conn, <<
            "SELECT current_user::text,session_user::text,sender::text,proof,"
            "current_setting('synchronous_commit')='on' AND "
            "NOT has_schema_privilege($1::name,$2::text,'USAGE') AND "
            "(SELECT count(*)=$3 AND bool_and(c.relpersistence='p' AND c.relowner=n.nspowner "
            " AND NOT c.relrowsecurity AND NOT c.relhasrules "
            " AND NOT EXISTS (SELECT FROM pg_trigger t WHERE t.tgrelid=c.oid AND NOT t.tgisinternal) "
            " AND NOT has_table_privilege(c.oid,'DELETE,TRUNCATE,TRIGGER,REFERENCES,MAINTAIN') "
            " AND (c.relname IN ('jobs','closed','answers') OR NOT has_any_column_privilege(c.oid,'UPDATE')) "
            " AND (c.relname<>'binding' OR NOT has_any_column_privilege(c.oid,'INSERT'))) "
            " FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace "
            " WHERE n.nspname=$2 AND c.relkind='r') "
            "FROM ",S/binary,".binding WHERE singleton"
        >>,[Service,S,Tables]),
        case Destination of
            "inbox" -> none;
            _ ->
                #{rows := [[Epoch]]} = pg_query(Conn,<<"SELECT epoch FROM ",S/binary,".binding WHERE singleton">>,[]),
                Epoch
        end
    end).

-ifdef(AIV_DELIVERY).
-define(DELIVER(Reader,Ns,Seal,Selection,Writer,S,Workers,Limit,Open),
        delivery({postgres,Reader,{pg_schema(Ns),Seal}},Selection,Writer,S,Workers,Limit,Open)).
-define(STEPS(Ns,Source,Command,Ticket,Tag), delivery_steps(Source,concludes(Ns,Command),Ticket,Tag)).
-define(OPEN(Queue,S,Late,Report), maps:put(open,delivery_open(Queue,S,Late),Report)).
-else.
-define(STEPS(Ns,Source,Command,Ticket,Tag), <<>>).
-define(DELIVER(Reader,Ns,Seal,Selection,Writer,S,Workers,Limit,Open),
        begin _ = {Selection,Open}, supervise(Writer,S,Workers,Limit,#{claims=>0,worker_failures=>0}) end).
-define(OPEN(Queue,S,Late,Report), begin _ = Late, Report end).
-endif.

execute(["status"],Reader,Ns,Seal,Selection,Writer,S) ->
    reconcile(Reader,Ns,Seal,Selection,Writer,S,status);
execute(["cancel",Hex],Reader,Ns,Seal,{_,_,_,Epoch},Writer,S) ->
    tx(Reader,fun(Conn) -> pg_start(Conn,Ns,{pg_schema(Ns),Seal}) end),
    <<Ticket:32/binary>> = binary:decode_hex(list_to_binary(Hex)),
    close(Epoch,Writer,S,Ticket);
execute([Action,Capacity,Concurrency],Reader,Ns,Seal,Selection,Writer,S) ->
    Limit = list_to_integer(Capacity),
    Workers = list_to_integer(Concurrency),
    Scan = reconcile(Reader,Ns,Seal,Selection,Writer,S,Limit),
    Done = case Action of
        "stage" -> #{};
        "deliver" -> ?DELIVER(Reader,Ns,Seal,Selection,Writer,S,Workers,Limit,maps:get(open,Scan,[]))
    end,
    #{staged := Staged} = Scan,
    Report = maps:merge(maps:remove(open,Scan),maps:remove(followed,Done)),
    maps:merge(Report#{staged:=Staged+maps:get(followed,Done,0)},tx(Writer,fun(Queue) -> late(Selection,Queue,S,status(Queue,S)) end)).

%% A person closes a delivery, and with it the decision that it belongs to. No
%% request of that decision leaves after this. The scan lock keeps a pass from
%% staging one meanwhile. It covers the answers that a review has shown, and no
%% other. One that nobody has seen stays in the review, and the report says so.
%% Whatever the review or an installation names has its way out here. Only a
%% request that may leave at this moment has to wait for the end of its lease.
close(none,Pool,S,Ticket) ->
    #{num_rows:=N} = pg_query(Pool, <<
        "UPDATE ",S/binary,".jobs SET state='cancelled',expires=NULL "
        "WHERE ticket=$1 AND state IN ('pending','active')"
    >>,[Ticket]),
    #{cancelled=>N =:= 1};
close(_,Pool,S,Ticket) ->
    walk(Pool,fun(Queue) ->
        lock(Queue,S),
        #{num_rows := Here} = pg_query(Queue, <<
            "WITH one AS (UPDATE ",S/binary,".jobs SET state='cancelled',expires=NULL "
            "WHERE ticket=$1 AND (state IN ",(among(states(closes)))/binary," "
            "OR (state IN ",(among(states(later)))/binary," AND expires<=clock_timestamp())) "
            "RETURNING ticket,root,commit,source,revision) "
            "INSERT INTO ",S/binary,".closed(ticket,root,commit,source,revision) SELECT * FROM one "
            "UNION ALL SELECT ticket,root,commit,source,revision FROM ",S/binary,".jobs "
            "WHERE ticket=$1 AND state IN ('sent','refused') AND ticket IN (SELECT ticket FROM ",(waiting(S))/binary," w) "
            "ON CONFLICT DO NOTHING"
        >>,[Ticket]),
        #{num_rows := There} = pg_query(Queue, <<
            "UPDATE ",S/binary,".closed SET state='closed' WHERE ticket=$1 AND state='unread'"
        >>,[Ticket]),
        #{num_rows := Seen} = pg_query(Queue, <<
            "UPDATE ",S/binary,".answers SET closed=true WHERE ticket=$1 AND shown AND NOT closed"
        >>,[Ticket]),
        pg_query(Queue, <<
            "UPDATE ",S/binary,".jobs SET state='cancelled',expires=NULL "
            "WHERE state IN ('pending','active') AND root IN (SELECT root FROM ",S/binary,".closed)"
        >>,[]),
        #{rows := [[Unseen]]} = pg_query(Queue, <<
            "SELECT count(*) FROM ",(waiting(S))/binary," w WHERE ticket=$1"
        >>,[Ticket]),
        maps:merge(#{cancelled=>Here + There + Seen > 0},case Unseen of 0 -> #{}; _ -> #{unseen=>Unseen} end)
    end).

%% A delivery can need a person without a job that says so: a former queue had
%% it, its answer came after somebody closed it, or the provider said two
%% different things about it. It counts all the same.
late({_,_,_,none},_,_,Report) -> Report;
late(_,Pool,S,#{escalated := N} = Report) ->
    #{rows := [[Late]]} = pg_query(Pool, <<
        "SELECT count(*) FROM (SELECT ticket FROM ",S/binary,".closed WHERE state='unread' "
        "UNION SELECT ticket FROM ",(waiting(S))/binary," w "
        "EXCEPT SELECT ticket FROM ",S/binary,".jobs WHERE state NOT IN ('cancelled','sent','refused')) t"
    >>,[]),
    Report#{escalated:=N+Late}.

%% The committed frame itself is the durable pending fact. A crash between
%% commit and this scan cannot lose work. A discarded scan publishes no jobs.
%% Scan a complete snapshot before exposing any new ticket. Only keyed opaque
%% identifiers ever enter the temporary table, with a fixed 16-frame cursor.
reconcile(Reader,Ns,Seal,{Field,_,Key,Epoch} = Selection,Writer,S,Limit) ->
    %% What former queues closed does not change while this one is installed, and
    %% a job of this one names its own root. Read it before the transaction. A
    %% lock on that table through a long walk would stop an installation.
    Rows = case Epoch of
        none -> [];
        _ -> pages(Writer,<<"SELECT ticket AS at,ticket,root,commit,state='unread' OR ticket IN (SELECT ticket FROM ",
                            (waiting(S))/binary," w) FROM ",S/binary,".closed">>,[])
    end,
    Closed = #{Commit => {Ticket,Root} || [Ticket,Root,Commit,_] <- Rows},
    Late = #{Commit => Ticket || [Ticket,_,Commit,true] <- Rows},
    walk(Writer,fun(Queue) ->
        lock(Queue,S),
        pg_query(Queue,<<"CREATE TEMP TABLE aiv_selection("
                         "ticket bytea PRIMARY KEY,source bytea,revision bigint,steps bytea,"
                         "commit bytea,root bytea) ON COMMIT DROP">>,[]),
        %% One round trip for many rows. A long history has thousands.
        Flush = fun() ->
            {_,Found} = put(aiv_selection,{0,[]}),
            Columns = [[element(I,Row) || Row <- Found] || I <- lists:seq(1,6)],
            pg_query(Queue,<<"INSERT INTO pg_temp.aiv_selection SELECT * FROM "
                             "unnest($1::bytea[],$2::bytea[],$3::bigint[],$4::bytea[],$5::bytea[],$6::bytea[])">>,Columns)
        end,
        put(aiv_selection,{0,[]}),
        put(aiv_late,[]),
        Read = walk(Reader,fun(Conn) ->
            Schema = pg_schema(Ns),
            pg_start(Conn,Ns,{Schema,Seal}),
            pg_cursor(Conn,Schema),
            Count = pg_walk(Conn,Seal,fun(_,Command,Texts) ->
                {Commit,{Root,Mine}} = case Epoch of
                    none -> {<<>>,{<<>>,[Ticket || {ok,Ticket} <- [selected(Selection,Command,Texts)]]}};
                    _ ->
                        Name = commit(Ns,Key,Texts),
                        {Name,lineage(Ns,Selection,Closed,Name,Command,Texts)}
                end,
                Place = fun() -> [_|At] = seal_metadata(Seal,Command), At end,
                is_map_key(Commit,Late) andalso
                    put(aiv_late,[[maps:get(Commit,Late)|Place()] ++ [term_to_binary(#{})] | get(aiv_late)]),
                case Mine of
                    [Ticket] ->
                        [Source,Revision] = Place(),
                        #{<<"value">> := #{Field := Tag}} = Command,
                        _ = Tag,
                        {N,Found} = get(aiv_selection),
                        put(aiv_selection,{N+1,[{Ticket,Source,Revision,?STEPS(Ns,Source,Command,Ticket,Tag),Commit,Root}|Found]}),
                        N < 4095 orelse Flush(),
                        ok;
                    [] -> ok
                end
            end),
            pg_count(Conn,Schema,Count)
        end),
        Flush(),
        fence(Queue,S,Epoch),
        reconcile_queue(Queue,S,Read,Limit,Epoch,erase(aiv_late))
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
reconcile_queue(Queue,S,Read,status,Epoch,_) ->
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
    late({none,none,none,Epoch},Queue,S,
         #{scanned=>Read,matched=>Matched,backlog=>Matched-Existing,pending=>Pending,
           active=>Active,expired=>Expired,sent=>Sent,cancelled=>Cancelled,dead=>Dead,retries=>Retries,
           sending=>Sending,refused=>Refused,unknown=>Unknown,escalated=>Escalated});
%% Counterpart to replay deduplication. Never dispatch orphaned jobs
%% after restoring an older or inconsistent source database.
reconcile_queue(Queue,S,Read,Limit,Epoch,Late) ->
        #{rows := [[true,true,Matched,Available,Existing]]} = pg_query(Queue, <<
            "SELECT NOT EXISTS(SELECT ticket FROM ",S/binary,".jobs EXCEPT SELECT ticket FROM pg_temp.aiv_selection),",
            (receipt_pairs(S))/binary,","
            "(SELECT count(*) FROM pg_temp.aiv_selection),"
            "greatest($1::bigint-count(*) FILTER(WHERE state IN ('pending','active')),0),count(*) "
            "FROM ",S/binary,".jobs"
        >>,[Limit]),
        %% A request that belongs to a closed decision begins closed.
        {Into,From} = case Epoch of
            none -> {<<"ticket">>,<<"ticket">>};
            _ -> {<<"ticket,commit,root,source,revision,state">>,
                  <<"ticket,commit,root,source,revision,CASE WHEN root IN (SELECT root FROM ",S/binary,".closed) "
                    "THEN 'cancelled' ELSE 'pending' END">>}
        end,
        #{num_rows := Added} = pg_query(Queue, <<
            "INSERT INTO ",S/binary,".jobs(",Into/binary,") SELECT ",From/binary," FROM pg_temp.aiv_selection a "
            "WHERE NOT EXISTS (SELECT FROM ",S/binary,".jobs b WHERE b.ticket=a.ticket) "
            "ORDER BY ticket LIMIT $1"
        >>,[Available]),
        ?OPEN(Queue,S,Late,#{scanned=>Read,matched=>Matched,staged=>Added,backlog=>Matched-Existing-Added}).

%% The scan of this pass has compared each job with its receipt. Its requests
%% have left since, so nothing here may take longer with each delivery that
%% ever ended than it takes to count them.
status(Pool,S) ->
    #{rows := [[Pending,Active,Sent,Cancelled,Dead,Sending,Refused,Unknown,Escalated,Sent]]} = pg_query(Pool, <<
        "SELECT count(*) FILTER(WHERE state='pending'),count(*) FILTER(WHERE state='active'),"
        "count(*) FILTER(WHERE state='sent'),count(*) FILTER(WHERE state='cancelled'),"
        "count(*) FILTER(WHERE state='dead'),count(*) FILTER(WHERE state='sending'),"
        "count(*) FILTER(WHERE state='refused'),count(*) FILTER(WHERE state='unknown'),"
        "count(*) FILTER(WHERE state='escalated'),(SELECT count(*) FROM ",S/binary,".inbox) "
        "FROM ",S/binary,".jobs"
    >>,[]),
    #{rows := Tickets} = pg_query(Pool, <<
        "SELECT encode(ticket,'hex') FROM ",S/binary,".jobs "
        "WHERE state IN ('pending','active') ORDER BY ticket LIMIT 32"
    >>,[]),
    #{pending=>Pending,active=>Active,sent=>Sent,cancelled=>Cancelled,dead=>Dead,
      sending=>Sending,refused=>Refused,unknown=>Unknown,escalated=>Escalated,
      tickets=>[Id || [Id] <- Tickets]}.
