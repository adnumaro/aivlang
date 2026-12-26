%% One private owner per dedicated listener VM. Only this process holds
%% the session map and its ordered expiry index. Reads never extend a lease.
%% A token has a share of the sessions. One more sign-in ends its oldest.
-define(SSR_SESSIONS, 1024).
-define(SSR_SESSION_SHARE, 16).

ssr_sessions_start() ->
    ssr_sessions_start(fun() -> erlang:monotonic_time(millisecond) end).

ssr_sessions_start(Clock) ->
    Parent = self(),
    Ready = make_ref(),
    Pid = spawn_link(fun() ->
        process_flag(sensitive, true),
        Owner = monitor(process, Parent),
        try register(aiv_ssr_sessions, self()) of
            true ->
                Parent ! {Ready, ok},
                %% Do not include process state in a crash report.
                try ssr_sessions_loop(Owner, Clock, #{}, gb_sets:empty())
                catch _:_ -> exit(ssr_sessions_failed) end
        catch error:badarg -> Parent ! {Ready, unavailable}
        end
    end),
    receive
        {Ready, ok} -> ok;
        {Ready, unavailable} -> error(ssr_sessions_unavailable)
    after 1000 ->
        exit(Pid, kill),
        error(ssr_sessions_unavailable)
    end.

ssr_sessions_new(Digest) when is_binary(Digest), byte_size(Digest) =:= 64 ->
    ssr_sessions_call({new, Digest}, full);
ssr_sessions_new(_) -> full.

ssr_sessions_get(Id) when is_binary(Id), byte_size(Id) =:= 64 ->
    ssr_sessions_call({get, Id}, missing);
ssr_sessions_get(_) -> missing.

ssr_sessions_drop(Id) when is_binary(Id), byte_size(Id) =:= 64 ->
    ssr_sessions_call({drop, Id}, ok);
ssr_sessions_drop(_) -> ok.

%% OTP call aliases discard late replies. A timed-out caller must not leave
%% an admission waiting in the mailbox. Always honor a queued revocation.
ssr_sessions_call(Request, Fallback) ->
    Deadline = erlang:monotonic_time(millisecond) + 1000,
    try gen_server:call(aiv_ssr_sessions, {Deadline, Request}, 1000) of
        unavailable -> Fallback;
        Reply -> Reply
    catch exit:_ -> Fallback end.

ssr_sessions_loop(Owner, Clock, Sessions, Index) ->
    Wait = case gb_sets:is_empty(Index) of
        true -> infinity;
        false ->
            {First, _} = gb_sets:smallest(Index),
            max(0, First - Clock())
    end,
    Event = receive
        {'DOWN', Owner, process, _, _} -> stop;
        {'$gen_call', {Pid, _} = From, {Deadline, Request}}
          when is_pid(Pid), node(Pid) =:= node(), is_integer(Deadline) ->
            {From, Deadline, Request};
        _ -> expire
    after Wait -> expire end,
    Now = Clock(),
    {Live, Pending} = ssr_sessions_expire(Now, Sessions, Index),
    case Event of
        stop -> ok;
        expire -> ssr_sessions_loop(Owner, Clock, Live, Pending);
        {Caller, Until, Op} ->
            Current = erlang:monotonic_time(millisecond) < Until,
            {Reply, Next, Queue} = ssr_sessions_apply(Op, Current, Now, Live, Pending),
            gen_server:reply(Caller, Reply),
            ssr_sessions_loop(Owner, Clock, Next, Queue)
    end.

ssr_sessions_expire(Now, Sessions, Index) ->
    case gb_sets:is_empty(Index) of
        true -> {Sessions, Index};
        false ->
            case gb_sets:smallest(Index) of
                {Until, Id} = Key when Until =< Now ->
                    ssr_sessions_expire(Now, maps:remove(Id, Sessions), gb_sets:delete(Key, Index));
                _ -> {Sessions, Index}
            end
    end.

ssr_sessions_apply({drop, Id}, _, _, Sessions, Index) ->
    case maps:take(Id, Sessions) of
        {{Until, _, _}, Rest} -> {ok, Rest, gb_sets:delete({Until, Id}, Index)};
        error -> {ok, Sessions, Index}
    end;
ssr_sessions_apply({get, Id}, true, _, Sessions, Index) ->
    Reply = case maps:find(Id, Sessions) of
        {ok, {_, Digest, Secret}} -> {ok, Digest, Secret};
        error -> missing
    end,
    {Reply, Sessions, Index};
ssr_sessions_apply({new, Digest}, true, Now, Sessions, Index)
  when is_binary(Digest), byte_size(Digest) =:= 64 ->
    Valid = re:run(Digest, <<"\\A[0-9a-f]{64}\\z">>, [{capture, none}]) =:= match,
    Own = [{Until, Id} || Id := {Until, D, _} <- Sessions, D =:= Digest],
    case Valid andalso length(Own) >= ?SSR_SESSION_SHARE of
        true ->
            {_, Oldest} = Key = lists:min(Own),
            ssr_sessions_insert(Digest, Now, maps:remove(Oldest, Sessions), gb_sets:delete(Key, Index));
        false when Valid, map_size(Sessions) < ?SSR_SESSIONS ->
            ssr_sessions_insert(Digest, Now, Sessions, Index);
        false -> {full, Sessions, Index}
    end;
ssr_sessions_apply(_, _, _, Sessions, Index) ->
    {unavailable, Sessions, Index}.

ssr_sessions_insert(Digest, Now, Sessions, Index) ->
    Id = binary:encode_hex(crypto:strong_rand_bytes(32), lowercase),
    case maps:is_key(Id, Sessions) of
        true -> {full, Sessions, Index};
        false ->
            Secret = crypto:strong_rand_bytes(32),
            Until = Now + 15 * 60 * 1000,
            %% A sub-binary must not keep an unrelated input buffer alive.
            Entry = {Until, binary:copy(Digest), Secret},
            {{ok, Id, Secret}, Sessions#{Id => Entry}, gb_sets:add({Until, Id}, Index)}
    end.
