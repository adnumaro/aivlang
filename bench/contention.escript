#!/usr/bin/env escript
%%! -noinput +S 4:4
%% Load exactly what the Aiv compiler packaged. No application source is replaced.
-mode(compile).
-define(STORE, 'aiv@once@chapters').

main([File, Shape, Clients, Observer, Rounds, Samples]) ->
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    lists:foreach(fun({Path, Bytes}) ->
        Name = list_to_atom(filename:rootname(Path)),
        {module, Name} = code:load_binary(Name, Path, Bytes)
    end, Files),
    Publish = case lists:keymember("aivapp@@narrative@publish.beam", 1, Files) of
        true -> fun 'aivapp@@narrative@publish':run/1;
        false -> fun 'narrative@publish':run/1
    end,
    Parent = self(),
    Workers = [spawn_link(fun() -> Parent ! {ready, self()}, worker(Parent, Publish) end)
               || _ <- lists:seq(1, list_to_integer(Clients))],
    [receive {ready, Pid} -> ok end || Pid <- Workers],
    Run = fun(I) -> sample(I, Workers, Shape, Observer, list_to_integer(Rounds), Publish) end,
    _ = Run(0),
    Measurements = [Run(I) || I <- lists:seq(1, list_to_integer(Samples))],
    io:put_chars([json:encode(#{otp => list_to_binary(erlang:system_info(otp_release)),
                                schedulers => erlang:system_info(schedulers_online),
                                measurements => Measurements}), "\n"]).

worker(Parent, Publish) ->
    receive
        {publish, Request} ->
            Start = erlang:monotonic_time(nanosecond),
            First = Publish(Request),
            Mid = erlang:monotonic_time(nanosecond),
            %% Simulate a lost reply. The client always retries without branching on First.
            Retry = Publish(Request),
            End = erlang:monotonic_time(nanosecond),
            Parent ! {self(), First, Retry, Start, Mid, End},
            worker(Parent, Publish)
    end.

prepare(Shape, Batch, Round, Workers) ->
    Base = <<(integer_to_binary(Batch))/binary, "-", (integer_to_binary(Round))/binary>>,
    [begin
         Id = <<Base/binary, "-", (integer_to_binary(Client))/binary>>,
         Key = case Shape of "shared" -> Base; "distinct" -> Id end,
         Value = <<"draft", Key/binary>>,
         case Shape =:= "distinct" orelse Client =:= 1 of
             true -> {ok, nil} = ?STORE:stage(Key, 1, Value);
             false -> ok
         end,
         {Pid, ?STORE:request(Key, 1, Id), Value, Id}
     end || {Client, Pid} <- lists:enumerate(Workers)].

%% All callers are ready before the first release. No caller advances to the
%% next target until every client in the current group has retried.
group(Inputs) ->
    [Pid ! {publish, Request} || {Pid, Request, _, _} <- Inputs],
    [receive
         {Pid, First, Retry, A, B, C} -> {Request, Value, Id, First, Retry, A, B, C}
     end || {Pid, Request, Value, Id} <- Inputs].

sample(Batch, Workers, Shape, Mode, Rounds, Publish) ->
    Inputs = [prepare(Shape, Batch, I, Workers) || I <- lists:seq(1, Rounds)],
    Observer = start_observer(Mode),
    Start = erlang:monotonic_time(nanosecond),
    Groups = [group(Row) || Row <- Inputs],
    Elapsed = erlang:monotonic_time(nanosecond) - Start,
    Events = stop_observer(Observer),
    Expected = case Shape of "shared" -> 1; "distinct" -> length(Workers) end,
    Counts = [verify(Row, Expected, Publish) || Row <- Groups],
    Wins = lists:sum(Counts),
    Duplicates = Rounds * length(Workers) - Wins,
    Times = lists:sort([T || Group <- Groups, {_, _, _, _, _, A, B, C} <- Group,
                             T <- [B - A, C - B]]),
    Overlaps = length([ok || Group <- Groups, overlapping(Group)]),
    N = length(Times),
    Percentile = fun(P) -> lists:nth((N * P + 99) div 100, Times) end,
    #{elapsed_ns => Elapsed, overlapping_rounds => Overlaps,
      outcomes => #{first_ok => Wins, retry_ok => Wins,
        first_duplicate => Duplicates, retry_duplicate => Duplicates},
      events => Events, post_checks => #{confirmed => Wins, conflict => Wins},
      latency_ns => [Percentile(50), Percentile(95), Percentile(99)]}.

%% Count a round only if two first-call intervals actually overlap.
overlapping(Group) ->
    Intervals = [{A, B} || {_, _, _, _, _, A, B, _} <- Group],
    lists:any(fun({Start, End}) ->
        length([ok || {A, B} <- Intervals, A < End, B > Start]) > 1
    end, Intervals).

verify(Row, Expected, Publish) ->
    %% Every success must identify the original request and return the staged
    %% bytes. Reusing the ID on a different target must fail even after a retry.
    Wins = [case {First, Retry} of
                {{ok, Receipt}, {ok, Receipt}} ->
                    {ok, Value} = ?STORE:confirm(Request, Receipt),
                    {error, conflict} = Publish(?STORE:request(<<"other">>, 1, Id)),
                    1;
                {{error, duplicate}, {error, duplicate}} -> 0;
                _ -> error(inconsistent_reply)
            end || {Request, Value, Id, First, Retry, _, _, _} <- Row],
    Expected = lists:sum(Wins).

start_observer("off") -> aiv_rt:observe_once(off), off;
start_observer("on") ->
    Pid = spawn_link(fun() -> observe(#{applied => 0, replayed => 0, duplicate => 0}) end),
    aiv_rt:observe_once(Pid),
    Pid.

stop_observer(off) -> null;
stop_observer(Pid) ->
    Pid ! {stop, self()},
    receive {Pid, Counts} -> Counts after 5000 -> error(observer_timeout) end.

observe(Counts) ->
    receive
        {aiv_once, Event} -> observe(count(Event, Counts));
        {stop, Parent} ->
            %% The unsubscribe reply and the events have the same sender.
            %% Drain all preceding events before reporting the sample.
            aiv_rt:observe_once(off),
            Parent ! {self(), drain(Counts)}
    end.

drain(Counts) ->
    receive {aiv_once, Event} -> drain(count(Event, Counts))
    after 0 -> Counts
    end.

count(#{outcome := Outcome} = Event, Counts) ->
    %% Reject extra fields, including accidental request or payload exposure.
    true = Event =:= #{resource => <<"chapters">>, operation => commit,
                       outcome => Outcome, wrote => Outcome =:= applied},
    Counts#{Outcome := maps:get(Outcome, Counts) + 1}.
