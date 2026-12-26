#!/usr/bin/env escript
%%! -noinput
-mode(compile).
-compile(nowarn_unused_function).

%% Ask the dispatcher's own code to run operations of the packaged program.
%% The test appends that code and changes only its clock. This process still
%% holds every variable that the test set, which is more than a dispatcher
%% keeps.
%% Each argument is one step. a+b runs two operations at the same time, like
%% two workers. The argument memory adds whether this process ever grew large.
%% The step within gives the later children that many milliseconds.
%% The step check prints why the queue may not run the adapter, or nothing.
main(Steps) -> ok = delivery_program([]), steps(Steps).

steps(["check" | Steps]) ->
    try delivery_program(['aivapp@@adapter']) catch throw:{refused, Why} -> io:put_chars(Why) end,
    steps(Steps);
steps(["within", Time | Steps]) ->
    persistent_term:put(test_clock, list_to_integer(Time)),
    steps(Steps);
steps(["memory" | Steps]) ->
    Start = erlang:memory(total),
    Self = self(),
    Watch = spawn_opt(fun() -> watch(Self, Start) end, [{priority, max}]),
    steps(Steps),
    Watch ! stop,
    receive {peak, Peak} when Peak - Start < 30000000 -> io:format("small~n");
            {peak, Peak} -> io:format("grew by ~b MB~n", [(Peak - Start) div 1000000])
    end;
steps(Steps) ->
    lists:foldl(fun(Step, N) ->
        Names = string:lexemes(Step, "+"),
        Runs = [{spawn_monitor(fun() -> exit({answer, one(Name, Number)}) end), Name}
                || {Name, Number} <- lists:zip(Names, lists:seq(N, N + length(Names) - 1))],
        [receive
             {'DOWN', Ref, process, Pid, {answer, Result}} -> io:format("~0p~n", [Result])
         %% Two tries of the patient clock, with room.
         after 240000 -> io:format("~s never came back~n", [Name])
         end || {{Pid, Ref}, Name} <- Runs],
        N + length(Names)
    end, 1, Steps).

one(Function, Number) ->
    Payment = {payment, pending, <<"o-1">>, 1200, <<"eur">>, <<>>, <<>>},
    Check = fun(Input) ->
        delivery_input(charge_input, [{own, ticket, string}, int, string, {own, order, string}, {own, ticket, string}], Input)
    end,
    Ticket = <<"t-", (integer_to_binary(Number))/binary>>,
    delivery_apply({'aivapp@@adapter', list_to_atom(Function)}, [Ticket, Payment], Check).

watch(To, Peak) ->
    receive stop -> To ! {peak, Peak}
    after 1 -> watch(To, max(Peak, erlang:memory(total)))
    end.
