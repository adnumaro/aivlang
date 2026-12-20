#!/usr/bin/env escript
%% Optional in-app delivery. Aiv classifies eligibility. PostgreSQL orders
%% subscriptions against the existing protected writer and durable acceptance.
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).

main([Name,Selector,Action|Args]) ->
    process_flag(sensitive,true),
    ok = logger:set_primary_config(level,none),
    try
        Ns = pg_namespace(Name),
        [Field,<<"Published">>] = binary:split(list_to_binary(Selector),<<"=">>),
        S = <<"aiv_followers_",Ns/binary>>,
        {_,_,Env,Service} = aiv_storage(),
        Seal = pg_keys(Ns,aiv_storage()),
        <<Key:32/binary>> = binary:decode_hex(list_to_binary(os:getenv("AIV_FOLLOWERS_KEY"))),
        true = Key =/= binary:decode_hex(list_to_binary(os:getenv(Env))),
        true = os:unsetenv(Env),
        true = os:unsetenv("AIV_FOLLOWERS_KEY"),
        Scope = [<<"aiv/followers/1">>,0,Ns,0,aiv_shape(),0,Field,0,<<"Published">>,0],
        Mac = fun(Label,Data) -> crypto:mac(hmac,sha256,Key,[Scope,Label,0,Data]) end,
        Binding = Mac(<<"binding">>,Service),
        Request = request(Action,Args,Mac),
        Report = case Action of
            A when A =:= "status"; A =:= "deliver"; A =:= "receipt" ->
                dispatch(Ns,S,Service,Seal,Field,Mac,Binding,Request);
            _ -> manage(Ns,S,Service,Seal,Field,Mac,Binding,Request)
        end,
        ok = file:write(standard_io,[json:encode(Report#{ok=>true}),$\n])
    catch _:_ -> halt(74) end.

request("install",[Role],_) -> {install,list_to_binary(Role)};
request("deliver",[],_) -> deliver;
request("status",[],_) -> status;
request(Action,[],Mac) ->
    Chapter = line(),
    <<Digest:32/binary>> = binary:decode_hex(line()),
    Pair = {Mac(<<"chapter">>,Chapter),Mac(<<"recipient">>,Digest)},
    case Action of
        "receipt" -> {receipt,Pair};
        "follow" -> {follow,Chapter,Pair};
        "unfollow" -> {unfollow,Chapter,Pair}
    end.

dispatch(Ns,S,Service,Seal,Field,Mac,Binding,Request) ->
    load_policy(),
    true = endpoint("AIV_DATABASE_URL") =:= endpoint("AIV_FOLLOWERS_DATABASE_URL"),
    Reader = connect("AIV_DATABASE_URL"),
    Receiver = connect("AIV_FOLLOWERS_DATABASE_URL"),
    {Result,New} = tx(Receiver,fun(Conn) ->
        %% Serialize scans before opening a ledger snapshot. Another
        %% sender cannot commit receipts from a later snapshot here.
        pg_query(Conn,<<"SELECT pg_advisory_xact_lock(1095325211,hashtext($1))">>,[S]),
        f_check(Conn,S,Service,Binding,receiver),
        Events = publications(Reader,Ns,Seal,Field,Mac),
        reconcile(Conn,S,Mac,Events,Request)
    end),
    %% A lost reply after commit is ambiguous. Read back the exact
    %% signed rows after acceptance before reporting success.
    lists:foreach(fun([C,P,E,V,Proof]) ->
        #{rows := [[C,V,Proof]]} = pg_query(Receiver, <<
            "SELECT chapter,revision,proof FROM ",S/binary,
            ".inbox WHERE publication=$1 AND recipient=$2"
        >>,[E,P])
    end,New),
    Result.

manage(Ns,S,Service,Seal,Field,Mac,Binding,Request) ->
    Admin = connect("AIV_ADMIN_DATABASE_URL"),
    tx(Admin,fun(Conn) ->
        Ledger = pg_schema(Ns),
        pg_query(Conn,<<"LOCK TABLE ",Ledger/binary,".contract IN ACCESS SHARE MODE">>,[]),
        pg_audit(Conn,Ns),
        Owner = pg_contract(Conn,Ledger,Seal,<<"read committed">>),
        #{rows := [[Owner]]} = pg_query(Conn, <<
            "SELECT pg_get_userbyid(nspowner)::text FROM pg_namespace WHERE nspname=$1"
        >>,[Ledger]),
        case Request of
            {install,Login} ->
                %% Pin the whole history while the receiver binding
                %% is created. Reject ambiguous old Published rows.
                pg_query(Conn,<<"LOCK TABLE ",Ledger/binary,".ledger IN SHARE MODE">>,[]),
                ets:delete(history(Conn,Ledger,Seal,Field,Mac)),
                ok = f_install(Conn,S,Service,Login,Binding),
                pg_audit(Conn,Ns),
                #{installed=>true};
            _ ->
                ok = f_check(Conn,S,Service,Binding,owner),
                subscribe(Conn,S,Ledger,Seal,Request)
        end
    end).

line() -> list_to_binary(string:trim(io:get_line(""))).

load_policy() ->
    Path = filename:join(filename:dirname(escript:script_name()),"aivapp@@notification.erl"),
    {ok,aivapp@@notification,Bin} = compile:file(Path,[binary,deterministic,return_errors]),
    {module,aivapp@@notification} = code:load_binary(aivapp@@notification,Path,Bin).

endpoint(Env) ->
    Options = pg_options(Env),
    [proplists:get_value(Field,Options) || Field <- [hostname,port,database]].

connect(Env) ->
    Pool = pg_connect(Env),
    true = os:unsetenv(Env),
    Pool.

tx(Pool,Fun) ->
    {ok,Result} = 'Elixir.Postgrex':transaction(Pool,Fun,[{timeout,60000}]),
    Result.

parse(Bytes) ->
    #{<<"value">> := Value,<<"actor">> := _} = Command = json:decode(Bytes),
    true = is_map(Value),
    {write,Command}.

subscribe(Conn,S,Ledger,Seal,{Action,Chapter,{C,P}}) ->
    %% One namespace barrier avoids retaining a lock per published chapter.
    %% Wait before taking any writer lock. Unrelated subscriptions can overlap.
    pg_query(Conn,<<"SELECT pg_advisory_xact_lock_shared(1095325210,hashtext($1))">>,[S]),
    %% Same keyed lock as pg_prior. Never take the revision snapshot before
    %% this wait. Joining after commit cannot acquire the reviewed revision.
    <<Lock:32/signed,_/binary>> = seal_index(Seal,<<"entity">>,Chapter),
    pg_query(Conn,<<"SELECT pg_advisory_xact_lock(1095325202,$1)">>,[Lock]),
    {Boundary,_} = pg_row(Conn,{Ledger,Seal},Chapter),
    SQL = case Action of
        follow ->
            %% Reopen only an empty interval at this very boundary. Replaying
            %% a follow while active must not reset its original lower bound.
            <<"INSERT INTO ",S/binary,".subscriptions AS old(chapter,recipient,joined) "
              "SELECT $1::bytea,$2::bytea,$3::bigint WHERE NOT EXISTS ("
              "SELECT FROM ",S/binary,".subscriptions WHERE chapter=$1 AND recipient=$2 AND left_at IS NULL) "
              "ON CONFLICT(chapter,recipient,joined) DO UPDATE SET left_at=NULL "
              "WHERE old.left_at=excluded.joined">>;
        unfollow ->
            <<"UPDATE ",S/binary,".subscriptions SET left_at=$3 "
              "WHERE chapter=$1 AND recipient=$2 AND left_at IS NULL">>
    end,
    #{num_rows:=N} = pg_query(Conn,SQL,[C,P,Boundary]),
    #{changed=>N =:= 1}.

%% No inbox writes until the entire authenticated history and its public
%% projections pass. Retain one opaque tuple per terminal publication.
publications(Pool,Ns,Seal,Field,Mac) ->
    tx(Pool,fun(Conn) ->
        Ledger = pg_schema(Ns),
        pg_start(Conn,Ns,{Ledger,Seal}),
        history(Conn,Ledger,Seal,Field,Mac)
    end).

history(Conn,Ledger,Seal,Field,Mac) ->
    Events = ets:new(publications,[private,ordered_set]),
    Prior = ets:new(previous,[private]),
    pg_cursor(Conn,Ledger),
    N = pg_walk(Conn,Seal,fun(_,Command,Bytes) ->
        #{<<"key">>:=K,<<"version">>:=V,<<"value">>:=Value,<<"actor">>:=Actor} = Command,
        C = Mac(<<"chapter">>,K),
        false = ets:member(Events,C),
        %% A normal write using the same record type could also spell
        %% Published. Require the authenticated intent and the identical
        %% reviewed draft. pg_walk orders all revisions of a key together.
        case {maps:get(Field,Value),maps:find(<<"publication">>,Command)} of
            {<<"Published">>,{ok,Field}} when V > 0 ->
                [{draft,K,V,Author,Previous}] = ets:take(Prior,draft),
                true = Actor =/= Author,
                Value = Previous#{Field := <<"Published">>},
                E = Mac(<<"event">>,Bytes),
                true = ets:insert_new(Events,{C,E,V+1}),
                ok;
            {<<"Draft">>,error} ->
                true = ets:insert(Prior,{draft,K,V+1,Actor,Value}),
                ok
        end
    end),
    pg_count(Conn,Ledger,N),
    ets:delete(Prior),
    Events.

reconcile(Conn,S,Mac,Events,Request) ->
    %% Hold through durable acceptance. A leave committed first must be
    %% visible to the following READ COMMITTED statement.
    pg_query(Conn,<<"SELECT pg_advisory_xact_lock(1095325210,hashtext($1))">>,[S]),
    Start = #{matched=>ets:info(Events,size),sent=>0,pending=>0,withdrawn=>0},
    {Report,New,Receipt} = ets:foldl(fun({C,E,V},Acc) ->
        #{rows:=Rows} = pg_query(Conn, <<
            "SELECT s.recipient,s.joined,coalesce(s.left_at,-1),i.publication,i.revision,i.proof "
            "FROM ",S/binary,".subscriptions s LEFT JOIN ",S/binary,
            ".inbox i USING(chapter,recipient) WHERE s.chapter=$1"
        >>,[C]),
        lists:foldl(fun([P,Joined,Left,Event,Revision,Proof],State) ->
            Class = aivapp@@notification:classify(Joined,Left,V,Event =/= nil),
            case Class of
                <<"excluded">> -> State;
                <<"withdrawn">> -> bump(withdrawn,State);
                <<"pending">> when Request =/= deliver -> bump(pending,State);
                _ ->
                    Signature = Mac(<<"receipt">>,[C,P,E,<<V:64>>]),
                    accept(Class,Conn,S,Request,[C,P,E,V,Signature],{Event,Revision,Proof},State)
            end
        end,Acc,Rows)
    end,{Start,[],#{delivered=>false}},Events),
    %% No unrelated, stale or orphaned receipt may substitute for a match.
    #{sent:=Sent} = Report,
    #{rows:=[[Sent]]} = pg_query(Conn,<<"SELECT count(*) FROM ",S/binary,".inbox">>,[]),
    case Request of
        {receipt,_} -> {Receipt,[]};
        _ -> {Report#{inserted=>length(New)},New}
    end.

bump(Key,{Report,New,Receipt}) ->
    {maps:update_with(Key,fun(N)->N+1 end,Report),New,Receipt}.

accept(<<"sent">>,_,_,Request,[C,P,E,V,Proof],{E,V,Proof},{Report,New,Receipt}) ->
    Notice = case Request of
        {receipt,{C,P}} ->
            #{delivered=>true,status=><<"Published">>,publication=>binary:encode_hex(E,lowercase),
              revision=>V,reviewed=>V-1};
        _ -> Receipt
    end,
    bump(sent,{Report,New,Notice});
accept(<<"pending">>,Conn,S,deliver,Row,{nil,nil,nil},{Report,New,Receipt}) ->
    #{num_rows:=1} = pg_query(Conn, <<
        "INSERT INTO ",S/binary,".inbox(chapter,recipient,publication,revision,proof) "
        "VALUES($1,$2,$3,$4,$5)"
    >>,Row),
    bump(sent,{Report,[Row|New],Receipt}).
