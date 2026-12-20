%% Ephemeral cursor hints for one listener. The HTTP handler authenticates the
%% session and checks the grant, field allowlist and UTF-16 offsets against the form.
ssr_presence_start() ->
    ssr_presence_start(fun() -> erlang:monotonic_time(millisecond) end).

ssr_presence_start(Clock) ->
    Parent = self(),
    Ready = make_ref(),
    Pid = spawn_link(fun() ->
        process_flag(sensitive, true),
        Owner = monitor(process, Parent),
        Salt = crypto:strong_rand_bytes(32),
        try register(aiv_ssr_presence, self()) of
            true ->
                Parent ! {Ready, ok},
                try ssr_presence_loop(Owner, Clock, Salt, #{}, infinity, #{})
                catch _:_ -> exit(ssr_presence_failed) end
        catch error:badarg -> Parent ! {Ready, unavailable}
        end
    end),
    receive
        {Ready, ok} -> ok;
        {Ready, unavailable} -> error(ssr_presence_unavailable)
    after 1000 ->
        exit(Pid, kill),
        error(ssr_presence_unavailable)
    end.

ssr_presence_valid(Id, Key, Epoch, Version) ->
    is_binary(Id) andalso byte_size(Id) =:= 64 andalso
    is_binary(Key) andalso byte_size(Key) > 0 andalso byte_size(Key) =< 128 andalso
    is_integer(Epoch) andalso Epoch >= 0 andalso Epoch < (1 bsl 63) andalso
    is_integer(Version) andalso Version >= 0 andalso Version < (1 bsl 63).

ssr_presence_put(Id, _, _, _, <<>>, _, _) ->
    ssr_presence_drop(Id);
ssr_presence_put(Id, Key, Epoch, Version, Field, Start, End)
  when is_binary(Field), byte_size(Field) =< 48, is_integer(Start), is_integer(End),
       0 =< Start, Start =< End, End < (1 bsl 32) ->
    case ssr_presence_valid(Id, Key, Epoch, Version) andalso
         re:run(Field, <<"\\A[a-z][a-z0-9_]*\\z">>, [{capture, none}]) =:= match of
        true ->
            %% Never retain a request buffer through a sub-binary.
            Scope = {binary:copy(Key), Epoch, Version},
            ssr_presence_call({put, binary:copy(Id), Scope, binary:copy(Field), Start, End}, full);
        false -> full
    end;
ssr_presence_put(_, _, _, _, _, _, _) -> full.

ssr_presence_drop(Id) when is_binary(Id), byte_size(Id) =:= 64 ->
    ssr_presence_call({drop, binary:copy(Id)}, ok);
ssr_presence_drop(_) -> ok.

ssr_presence_list(Id, Key, Epoch, Version) ->
    case ssr_presence_valid(Id, Key, Epoch, Version) of
        true -> ssr_presence_call({list, binary:copy(Id), {binary:copy(Key), Epoch, Version}}, []);
        false -> []
    end.

ssr_presence_call(Request, Fallback) ->
    Deadline = erlang:monotonic_time(millisecond) + 250,
    try gen_server:call(aiv_ssr_presence, {Deadline, Request}, 250)
    catch exit:_ -> Fallback end.

%% Next is a lower bound on the next expiry. Replacing or dropping a cursor
%% can cause one early sweep, but never grows a queue of obsolete timers.
ssr_presence_loop(Owner, Clock, Salt, Entries, Next, Readers) ->
    Wait = case Next of infinity -> infinity; _ -> max(0, Next - Clock()) end,
    Event = receive
        {'DOWN', Owner, process, _, _} -> stop;
        {'DOWN', Ref, process, _, _} -> {done, Ref, []};
        {verified, Ref, Ids} -> {done, Ref, Ids};
        {'$gen_call', {Pid, _} = From, {Deadline, Request}}
          when is_pid(Pid), node(Pid) =:= node(), is_integer(Deadline) ->
            {From, Deadline, Request};
        _ -> sweep
    after Wait -> sweep end,
    Now = Clock(),
    {Live, Due} = ssr_presence_expire(Now, Entries, Next),
    case Event of
        stop -> ok;
        sweep -> ssr_presence_loop(Owner, Clock, Salt, Live, Due, Readers);
        {done, Monitor, Verified} ->
            Remaining = ssr_presence_finish(Monitor, Verified, Live, Readers),
            ssr_presence_loop(Owner, Clock, Salt, Live, Due, Remaining);
        {Caller, Until, {list, Viewer, Scope}} ->
            Active = ssr_presence_read(Caller, Until, Viewer, Scope, Live, Readers),
            ssr_presence_loop(Owner, Clock, Salt, Live, Due, Active);
        {Caller, Until, Op} ->
            Current = erlang:monotonic_time(millisecond) < Until,
            {Reply, Updated, Earliest} = ssr_presence_write(Op, Current, Now, Live, Due, Salt),
            gen_server:reply(Caller, Reply),
            ssr_presence_loop(Owner, Clock, Salt, Updated, Earliest, Readers)
    end.

ssr_presence_expire(Now, Entries, Next) when Now < Next -> {Entries, Next};
ssr_presence_expire(Now, Entries, _) ->
    maps:fold(fun
        (Id, {Until, _, _} = Entry, {Live, Due}) when Now < Until ->
            {Live#{Id => Entry}, min(Due, Until)};
        (_, _, Acc) -> Acc
    end, {#{}, infinity}, Entries).

%% Always honor a queued logout, but never refresh a timed-out update.
ssr_presence_write({drop, Id}, _, _, Entries, Next, _) ->
    {ok, maps:remove(Id, Entries), Next};
ssr_presence_write({put, Id, Scope, Field, Start, End}, true, Now, Entries, Next, Salt)
  when map_size(Entries) < 1024; is_map_key(Id, Entries) ->
    %% Stable across moves and expiry, unlinkable after listener restart.
    <<Alias:8/binary, _/binary>> = crypto:mac(hmac, sha256, Salt, Id),
    Peer = #{<<"user">> => binary:encode_hex(Alias, lowercase), <<"field">> => Field,
             <<"start">> => Start, <<"end">> => End},
    Until = Now + 6000,
    {ok, Entries#{Id => {Until, Scope, Peer}}, min(Next, Until)};
ssr_presence_write(_, _, _, Entries, Next, _) ->
    {full, Entries, Next}.

%% Only a bounded set of sensitive readers sees candidate IDs. A stalled
%% session lookup cannot block writes or logout. The caller gets public maps.
ssr_presence_read(From, Deadline, Viewer, Scope, Entries, Readers) ->
    case map_size(Readers) < 16 andalso erlang:monotonic_time(millisecond) < Deadline of
        true ->
            Rows = [{maps:get(<<"user">>, Peer), Id}
                    || Id := {_, S, Peer} <- Entries, S =:= Scope, Id =/= Viewer],
            ssr_presence_check(Rows, From, Scope, Deadline, Readers);
        false -> ssr_presence_check([], From, Scope, Deadline, Readers)
    end.

ssr_presence_check([], From, _, _, Readers) ->
    gen_server:reply(From, []),
    Readers;
ssr_presence_check(Rows, From, Scope, Deadline, Readers) ->
    Parent = self(),
    {Pid, Ref} = spawn_monitor(fun() ->
        process_flag(sensitive, true),
        receive
            {check, Tag, Candidates} ->
                Result = try ssr_presence_live(lists:sort(Candidates), Deadline, 32, [])
                         catch _:_ -> [] end,
                Parent ! {verified, Tag, Result}
        after 250 -> ok end
    end),
    Pid ! {check, Ref, Rows},
    Readers#{Ref => {From, Scope}}.

ssr_presence_live([], _, _, Acc) -> lists:reverse(Acc);
ssr_presence_live(_, _, 0, Acc) -> lists:reverse(Acc);
ssr_presence_live([{_, Id} | Rest], Deadline, Left, Acc) ->
    case erlang:monotonic_time(millisecond) < Deadline of
        false -> [];
        true ->
            case ssr_sessions_get(Id) of
                {ok, _, _} -> ssr_presence_live(Rest, Deadline, Left - 1, [Id | Acc]);
                missing -> ssr_presence_live(Rest, Deadline, Left, Acc)
            end
    end.

%% Recheck the live scope after the asynchronous reads. Logout, moves and
%% cursor expiry while waiting for the session store must take effect.
ssr_presence_finish(Ref, Ids, Entries, Readers) ->
    case maps:take(Ref, Readers) of
        {{From, Scope}, Rest} ->
            Peers = [Peer || Id <- Ids, {_, S, Peer} <- [maps:get(Id, Entries, missing)],
                             S =:= Scope],
            gen_server:reply(From, Peers),
            Rest;
        error -> Readers
    end.
