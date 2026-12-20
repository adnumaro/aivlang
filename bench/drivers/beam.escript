#!/usr/bin/env escript
-mode(compile).
main([Language, Task, Count, Workers, Samples]) ->
    {F, L} = load(Language),
    Data = list_to_tuple(rows([])),
    Job = case Task of "fee" -> {fee, F}; "ledger" -> {ledger, L} end,
    case list_to_integer(Count) of
        0 -> lists:foreach(fun(R) -> print(apply_row(Job, R)) end, tuple_to_list(Data));
        N ->
            persistent_term:put(inputs, Data),
            [bench(Job,N,list_to_integer(Workers)) || _ <- lists:seq(0,list_to_integer(Samples))]
    end.

load("aiv") ->
    {ok, Sections} = escript:extract("build/driver.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    lists:foreach(fun({Path, Bytes}) ->
        Name = list_to_atom(filename:rootname(Path)),
        {module, Name} = code:load_binary(Name, Path, Bytes)
    end, Files),
    case lists:keymember("aivapp@@fee.beam", 1, Files) orelse
         lists:keymember("aivapp@@ledger.beam", 1, Files) of
        true -> {'aivapp@@fee', 'aivapp@@ledger'};
        false -> {fee, ledger}
    end;
load("gleam") ->
    true = code:add_patha("build/dev/erlang/trial/ebin"),
    {fee, ledger};
load("elixir") ->
    true = code:add_patha("elixir_ebin"),
    true = code:add_patha("ebin"),
    {'Elixir.Fee','Elixir.Ledger'}.

rows(Acc) ->
    case io:get_line("") of
        eof -> lists:reverse(Acc);
        Line -> rows([list_to_tuple([list_to_integer(X) || X <- string:lexemes(Line," \n\r")])|Acc])
    end.

apply_row({fee,M},{A,B,C}) -> M:fee(A,B,C);
apply_row({ledger,M},{A,B,C,D,E,F,G,H,I,J,K,L}) -> M:step({A,B,C,D,E,F,G,H},I,J,K,L).

print(N) when is_integer(N) -> io:format("~B~n",[N]);
print(Row) -> io:format("~B ~B ~B ~B ~B ~B ~B ~B ~B~n",tuple_to_list(Row)).

bench(Job,N,W) ->
    Me = self(),
    Start = erlang:monotonic_time(nanosecond),
    Jobs = [spawn_monitor(fun() ->
        Data = persistent_term:get(inputs),
        Me ! {self(), loop(Job,Data,K*(N div W),(K+1)*(N div W),0)}
    end) || K <- lists:seq(0,W-1)],
    Sum = lists:sum([receive
        {Pid,V} -> erlang:demonitor(Ref,[flush]), V;
        {'DOWN',Ref,process,Pid,Why} -> error(Why)
    end || {Pid,Ref} <- Jobs]),
    io:format("~B ~B~n",[erlang:monotonic_time(nanosecond)-Start,Sum]).

loop(_,_,N,N,S) -> S;
loop(Job,Data,I,N,S) ->
    Value = apply_row(Job,element(1+(I band (tuple_size(Data)-1)),Data)),
    Delta = case Value of
        {A,B,C,D,E,F,G,H,K} -> A+2*B+3*C+4*D+5*E+6*F+7*G+8*H+9*K;
        Price -> Price
    end,
    loop(Job,Data,I+1,N,S+Delta).
