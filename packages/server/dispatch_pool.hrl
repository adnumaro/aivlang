tx(Pool,Fun) ->
    {ok, Result} = pg_transaction(Pool,Fun,[{timeout,60000}]),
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
                            exit({delivery,deliver(Pool,S,Ticket,Owner)})
                    after 5000 -> exit(expired) end
                end),
                Pid ! {deliver,Parent,Ticket,Owner},
                {Pid,Ref,Ticket,Owner}
            end,Leases),
            Results = [settle(Pool,S,Actor) || Actor <- Watch],
            Failures = length([failed || {worker_failed,_} <- Results]),
            N = length(Leases),
            Next = Report#{claims:=maps:get(claims,Report)+N,
                           worker_failures:=maps:get(worker_failures,Report)+Failures},
            supervise(Pool,S,Workers,Budget-N,Next)
    end.

%% SKIP LOCKED is only for work selection. Exhausted and cancelled tickets
%% remain tombstones. An expired final lease must be swept even after a kill.
claim(Pool,S,Count) -> claim(Pool,S,Count,<<>>,[],2).

%% An external delivery narrows the selection and holds a longer lease.
%% Each statement sees one expiry cutoff. A wait before the grant must
%% neither move that cutoff nor take time off the new lease.
claim(Pool,S,Count,Filter,Params,Lease) ->
    tx(Pool,fun(Conn) ->
        pg_query(Conn, <<
            "UPDATE ",S/binary,".jobs SET state='dead',expires=NULL "
            "WHERE state='active' AND attempt=3 AND expires<=statement_timestamp()"
        >>,[]),
        #{rows := Rows} = pg_query(Conn, <<
            "SELECT ticket FROM ",S/binary,".jobs WHERE ",Filter/binary,"attempt<3 AND "
            "(state='pending' OR (state='active' AND expires<=statement_timestamp())) "
            "ORDER BY ticket LIMIT $1 FOR UPDATE SKIP LOCKED"
        >>,[Count|Params]),
        [begin
            Owner = crypto:strong_rand_bytes(16),
            #{num_rows:=1} = pg_query(Conn, <<
                "WITH grant_work AS (UPDATE ",S/binary,".jobs "
                "SET owner=$2,attempt=attempt+1,state='active',expires=clock_timestamp()+$3::bigint*interval '1 second' "
                "WHERE ticket=$1 RETURNING ticket,attempt,owner) "
                "INSERT INTO ",S/binary,".ownership(ticket,attempt,owner) SELECT * FROM grant_work"
            >>,[Ticket,Owner,Lease]),
            {Ticket,Owner}
        end || [Ticket] <- Rows]
    end).

%% Both completion and release require the recorded current attempt. Never
%% overwrite evidence of a conflicting receipt during recovery.
live_grant(S) ->
    <<"j.ticket=$1 AND j.state='active' AND j.owner=$2 AND j.expires>clock_timestamp() "
      "AND EXISTS (SELECT FROM ",S/binary,".ownership o "
      "WHERE (o.ticket,o.attempt,o.owner)=(j.ticket,j.attempt,j.owner)) "
      "AND NOT EXISTS (SELECT FROM ",S/binary,".inbox i WHERE i.ticket=j.ticket)">>.

%% UPDATE and INSERT form a single SQL statement. Zero affected rows alone
%% cannot distinguish a lost acknowledgement from a lost grant.
deliver(Pool,S,Ticket,Owner) ->
    #{num_rows := Affected} = pg_query(Pool, <<
        "WITH completed AS (UPDATE ",S/binary,".jobs j SET state='sent',expires=NULL "
        "WHERE ",(live_grant(S))/binary," "
        "RETURNING ticket,owner) "
        "INSERT INTO ",S/binary,".inbox(ticket,owner) SELECT * FROM completed"
    >>,[Ticket,Owner]),
    case Affected of
        1 -> committed;
        0 -> receipt(Pool,S,Ticket,Owner)
    end.

%% Use a fresh statement snapshot after any competing update has committed.
%% Only an exact current grant with its own durable receipt can confirm.
receipt(Pool,S,Ticket,Owner) ->
    #{rows:=Rows} = pg_query(Pool, <<
        "SELECT j.state='sent',j.owner=$2,i.ticket IS NOT NULL,i.owner=j.owner "
        "FROM ",S/binary,".jobs j JOIN ",S/binary,".ownership o USING(ticket,attempt,owner) "
        "LEFT JOIN ",S/binary,".inbox i USING(ticket) WHERE j.ticket=$1"
    >>,[Ticket,Owner]),
    case Rows of
        [[true,true,true,true]] -> confirmed;
        [[true,false,true,true]] -> no_authority;
        [[false,_,false,_]] -> no_authority;
        _ -> exit(inconsistent_receipt)
    end.

settle(Pool,S,{Pid,Ref,Ticket,Owner}) ->
    receive
        {'DOWN',Ref,process,Pid,{delivery,Outcome}}
          when Outcome =:= committed; Outcome =:= confirmed; Outcome =:= no_authority -> Outcome;
        {'DOWN',Ref,process,Pid,inconsistent_receipt} -> exit(inconsistent_receipt);
        {'DOWN',Ref,process,Pid,_} -> release(Pool,S,Ticket,Owner)
    after 6000 ->
        exit(Pid,kill),
        demonitor(Ref,[flush]),
        release(Pool,S,Ticket,Owner)
    end.

%% A worker can fail even when its receipt survives. Count the worker exit
%% independently of the durable outcome. A dead supervisor leaves a lease.
release(Pool,S,Ticket,Owner) ->
    #{num_rows:=Affected} = pg_query(Pool, <<
        "UPDATE ",S/binary,".jobs j SET expires=NULL,"
        "state=CASE WHEN attempt=3 THEN 'dead' ELSE 'pending' END "
        "WHERE ",(live_grant(S))/binary
    >>,[Ticket,Owner]),
    case Affected of
        1 -> {worker_failed,released};
        0 -> {worker_failed,receipt(Pool,S,Ticket,Owner)}
    end.
