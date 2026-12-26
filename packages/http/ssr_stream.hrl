%% One admission process per HTTPS listener VM. Call ssr_stream_start/0
%% once at listener startup. After checking the POST, return the reply
%% {ssr_stream, Digest, Poll}. Only the new socket owner receives the closure.
%% The digest names whose share of the streams this one takes.
%%
%% Poll(LastVersion) revalidates the session and grants on every call.
%% Start at 0. Return {ok, Version, PublicSnapshot}, denied or unavailable.
%% The snapshot is already safe for this recipient. Keep credentials,
%% private fields and database leases out of it. Reconnect for a fresh view.
-define(SSR_STREAM_LIMIT, 32).
-define(SSR_STREAM_SHARE, 8).
-define(SSR_STREAM_LIFETIME, 60000).

ssr_stream_start() ->
    Owner = self(),
    Pid = spawn_link(fun() ->
        process_flag(sensitive, true),
        process_flag(trap_exit, true),
        ssr_stream_slots(monitor(process, Owner), #{})
    end),
    try register(aiv_ssr_streams, Pid) of
        true -> ok
    catch error:badarg ->
        unlink(Pid),
        exit(Pid, kill),
        error(ssr_stream_unavailable)
    end.

%% Reserve before spawning. A stalled poll or send cannot postpone the
%% deadline. Keep the slot occupied until the worker has actually exited.
%% One stream beyond the share of a token ends its oldest.
ssr_stream_slots(Owner, Slots) ->
    receive
        {'DOWN', Owner, process, _, _} -> exit(shutdown);
        {'$gen_call', {Caller, _} = From, {open, Until, Digest}}
          when is_pid(Caller), node(Caller) =:= node(), is_integer(Until), is_binary(Digest) ->
            Free = ssr_stream_share(Digest, Slots),
            Now = erlang:monotonic_time(millisecond),
            case map_size(Free) < ?SSR_STREAM_LIMIT andalso Now < Until of
                true ->
                    Ticket = make_ref(),
                    End = Now + ?SSR_STREAM_LIFETIME,
                    Worker = spawn_opt(fun() -> ssr_stream_wait(Ticket, End) end,
                        [link, {max_heap_size, #{size => 4000000, kill => true,
                                               error_logger => false}}]),
                    Timer = erlang:start_timer(?SSR_STREAM_LIFETIME, self(), Worker),
                    gen_server:reply(From, {ok, Worker, Ticket}),
                    Order = erlang:unique_integer([monotonic]),
                    ssr_stream_slots(Owner, Free#{Worker => {Timer, Order, binary:copy(Digest)}});
                false ->
                    gen_server:reply(From, full),
                    ssr_stream_slots(Owner, Free)
            end;
        {timeout, Timer, Worker} when element(1, map_get(Worker, Slots)) =:= Timer ->
            exit(Worker, kill),
            ssr_stream_slots(Owner, Slots);
        {'EXIT', Worker, _} when is_map_key(Worker, Slots) ->
            {{Timer, _, _}, Next} = maps:take(Worker, Slots),
            erlang:cancel_timer(Timer),
            ssr_stream_slots(Owner, Next);
        _ -> ssr_stream_slots(Owner, Slots)
    end.

ssr_stream_share(Digest, Slots) ->
    Own = [{Order, Worker} || Worker := {_, Order, D} <- Slots, D =:= Digest],
    case length(Own) >= ?SSR_STREAM_SHARE of
        false -> Slots;
        true ->
            {_, Oldest} = lists:min(Own),
            {{Timer, _, _}, Rest} = maps:take(Oldest, Slots),
            erlang:cancel_timer(Timer),
            exit(Oldest, kill),
            receive {'EXIT', Oldest, _} -> Rest end
    end.

%% The reader closes the socket on every result except handed_off.
%% Do not call Poll, write a success response or wait for a client here.
ssr_stream_handoff({ssl, Socket} = Transport, {ssr_stream, Digest, Poll}) when is_function(Poll, 1) ->
    Until = erlang:monotonic_time(millisecond) + 500,
    Admission = try gen_server:call(aiv_ssr_streams, {open, Until, Digest}, 500)
                catch exit:_ -> full end,
    case Admission of
        {ok, Worker, Ticket} ->
            case try ssl:controlling_process(Socket, Worker) catch _:_ -> closed end of
                ok ->
                    Worker ! {Ticket, Socket, Poll},
                    handed_off;
                _ ->
                    Worker ! {Ticket, cancel},
                    rejected
            end;
        full -> web_respond(Transport, 503, #{<<"error">> => <<"unavailable">>}, false)
    end;
ssr_stream_handoff(_, _) -> rejected.

ssr_stream_wait(Ticket, End) ->
    process_flag(sensitive, true),
    receive
        {Ticket, Socket, Poll} ->
            try
                %% One input notification suffices. A disconnect or any
                %% further client bytes end this one-request HTTP exchange.
                ok = ssl:setopts(Socket, [{packet, raw}, {active, once},
                    {send_timeout, 1000}, {send_timeout_close, true}]),
                ok = ssl:send(Socket, <<
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n"
                    "Cache-Control: no-store\r\nX-Accel-Buffering: no\r\n"
                    "Content-Security-Policy: default-src 'none'; frame-ancestors 'none'; base-uri 'none'\r\n"
                    "X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n"
                    "Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n">>),
                ssr_stream_poll(Socket, Poll, End, 0, undefined, 0)
            catch _:_ -> ok
            after
                try ssl:close(Socket, 250) catch _:_ -> ok end
            end;
        {Ticket, cancel} -> ok
    after 1000 -> ok end.

%% A version change can carry HTML once. Its omission on the next poll
%% is not an edit. Presence and permission changes still count immediately.
ssr_stream_changed(Same, Same) -> false;
ssr_stream_changed(undefined, _) -> true;
ssr_stream_changed(Previous, Current) ->
    maps:without([<<"html">>, html], Previous) =/= Current.

ssr_stream_poll(Socket, Poll, End, Last, Previous, Sent) ->
    Start = erlang:monotonic_time(millisecond),
    true = Start < End,
    case Poll(Last) of
        {ok, Version, Snapshot} when is_integer(Version), Version >= 0, is_map(Snapshot) ->
            true = erlang:monotonic_time(millisecond) < End,
            %% Use the poll clock so a slower first read does not defer
            %% the heartbeat by an extra polling interval.
            Next = case Version =/= Last orelse ssr_stream_changed(Previous, Snapshot)
                        orelse Start - Sent >= 2000 of
                true ->
                    ok = ssr_stream_send(Socket, Snapshot),
                    Start;
                false -> Sent
            end,
            Wait = max(0, Start + 500 - erlang:monotonic_time(millisecond)),
            receive
                {ssl_closed, Socket} -> ok;
                {ssl_error, Socket, _} -> ok;
                {ssl, Socket, _} -> ok
            after Wait -> ssr_stream_poll(Socket, Poll, End, Version, Snapshot, Next)
            end;
        denied -> ssr_stream_send(Socket, #{<<"denied">> => true});
        unavailable -> ok
    end.

%% JSON escapes CR and LF inside strings. A single data line needs neither
%% a replay ID nor a named event. Only send the freshly authorized snapshot.
ssr_stream_send(Socket, Snapshot) ->
    Bytes = json:encode(Snapshot),
    true = iolist_size(Bytes) =< 1048576,
    ssl:send(Socket, [<<"data: ">>, Bytes, <<"\n\n">>]).
