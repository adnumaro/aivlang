tx(Pool,Fun) ->
    {ok, Result} = 'Elixir.Postgrex':transaction(Pool,Fun,[{timeout,60000}]),
    Result.

%% Pull work in bounded waves. One grant, one monitored process, one attempt.
%% Only an inbox connection and opaque lease identifiers reach the worker.
supervise(_,_,_,0,Report) -> Report;
supervise(Pool,S,Workers,Budget,Report) ->
    Leases = claim(Pool,S,min(Workers,Budget)),
    case Leases of
        [] -> Report;
        _ ->
            Parent = self(),
            Watch = lists:map(fun({Ticket,Owner}) ->
                {Pid,Ref} = spawn_monitor(fun() ->
                    receive
                        {deliver,Parent,Ticket,Owner} ->
                            ok = deliver(Pool,S,Ticket,Owner)
                    after 5000 -> exit(expired) end
                end),
                Pid ! {deliver,Parent,Ticket,Owner},
                {Pid,Ref,Ticket,Owner}
            end,Leases),
            Failures = lists:sum([settle(Pool,S,Actor) || Actor <- Watch]),
            N = length(Leases),
            Next = Report#{claims:=maps:get(claims,Report)+N,
                           worker_failures:=maps:get(worker_failures,Report)+Failures},
            supervise(Pool,S,Workers,Budget-N,Next)
    end.

%% SKIP LOCKED is only for work selection. Exhausted and cancelled tickets
%% remain tombstones. An expired final lease must be swept even after a kill.
claim(Pool,S,Count) ->
    tx(Pool,fun(Conn) ->
        pg_query(Conn, <<
            "UPDATE ",S/binary,".jobs SET state='dead',expires=NULL "
            "WHERE state='active' AND attempt=3 AND expires<=clock_timestamp()"
        >>,[]),
        #{rows := Rows} = pg_query(Conn, <<
            "SELECT ticket FROM ",S/binary,".jobs WHERE attempt<3 AND "
            "(state='pending' OR (state='active' AND expires<=clock_timestamp())) "
            "ORDER BY ticket LIMIT $1 FOR UPDATE SKIP LOCKED"
        >>,[Count]),
        [begin
            Owner = crypto:strong_rand_bytes(16),
            #{num_rows:=1} = pg_query(Conn, <<
                "WITH grant_work AS (UPDATE ",S/binary,".jobs "
                "SET owner=$2,attempt=attempt+1,state='active',expires=clock_timestamp()+interval '2 seconds' "
                "WHERE ticket=$1 RETURNING ticket,attempt,owner) "
                "INSERT INTO ",S/binary,".ownership(ticket,attempt,owner) SELECT * FROM grant_work"
            >>,[Ticket,Owner]),
            {Ticket,Owner}
        end || [Ticket] <- Rows]
    end).

%% UPDATE and INSERT form a single SQL statement. A lost acknowledgement
%% never produces a second materialization. A late worker loses its fence.
deliver(Pool,S,Ticket,Owner) ->
    #{num_rows := Affected} = pg_query(Pool, <<
        "WITH completed AS (UPDATE ",S/binary,".jobs SET state='sent',expires=NULL "
        "WHERE ticket=$1 AND state='active' AND owner=$2 AND expires>clock_timestamp() "
        "RETURNING ticket,owner) "
        "INSERT INTO ",S/binary,".inbox(ticket,owner) SELECT * FROM completed"
    >>,[Ticket,Owner]),
    true = Affected =:= 0 orelse Affected =:= 1,
    ok.

settle(Pool,S,{Pid,Ref,Ticket,Owner}) ->
    receive
        {'DOWN',Ref,process,Pid,normal} -> 0;
        {'DOWN',Ref,process,Pid,_} -> release(Pool,S,Ticket,Owner)
    after 6000 ->
        exit(Pid,kill),
        demonitor(Ref,[flush]),
        release(Pool,S,Ticket,Owner)
    end.

%% The owner token must still match. If the SQL commit beat a process exit,
%% this update touches no row. A dead supervisor leaves a timed lease.
release(Pool,S,Ticket,Owner) ->
    pg_query(Pool, <<
        "UPDATE ",S/binary,".jobs SET expires=NULL,"
        "state=CASE WHEN attempt=3 THEN 'dead' ELSE 'pending' END "
        "WHERE ticket=$1 AND state='active' AND owner=$2"
    >>,[Ticket,Owner]),
    1.
