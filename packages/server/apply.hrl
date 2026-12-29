%% Application code never runs in the process that holds the credentials, the
%% connections and the queue. That process does not even contain it. Each
%% operation runs in a new operating system process that starts with only the
%% settings OTP needs. It receives the program and one question over a pipe and
%% answers with one term. Check is the host's own validation of that term.
%% failed is the program's own answer: its operation stopped, worked too long
%% or returned another type. lost means that no process gave a usable answer.
%% It is tried once more first, because it can be the machine's fault. large
%% means that the answer passed the limit of the pipe.
-define(AIV_CHILD, "P=open_port({fd,0,1},[binary,{packet,4}]),receive{P,{data,B}}->"
                   "{module,aiv_apply}=code:load_binary(aiv_apply,[],B),aiv_apply:main(P)end.").
-define(AIV_ANSWER, 2097152).

%% Read the program once, before any part of it runs anywhere. A child that
%% changed the files later would change nothing. Then ask whether the queue may
%% run it, before a delivery is claimed.
delivery_program(Roots) ->
    Home = filename:dirname(filename:absname(escript:script_name())),
    {ok,Child} = file:read_file(filename:join(Home,"child.bin")),
    persistent_term:put(delivery_program,Child),
    case delivery_ask({check,Roots},fun(Why) when is_binary(Why) -> Why end,2) of
        {ok,<<>>} -> ok;
        {ok,Why} -> throw({refused,Why})
    end.

delivery_apply({Module,Function},Arguments,Check) -> delivery_ask({Module,Function,Arguments},Check,2).

delivery_ask(_,_,0) -> lost;
delivery_ask(Question,Check,Tries) ->
    case try delivery_child(term_to_binary(Question)) catch _:_ -> lost end of
        {ok,Bytes} -> delivery_checked(fun() -> Check(delivery_term(Bytes)) end);
        failed -> failed;
        large -> large;
        lost -> delivery_ask(Question,Check,Tries-1)
    end.

%% A compressed term says how much memory it wants. No honest child sends one.
delivery_term(<<131,Tag,_/binary>> = Bytes) when Tag =/= 80 ->
    Term = binary_to_term(Bytes,[safe]),
    true = delivery_short(Term),
    Term.

%% The time to write a number in decimal grows with the square of its length,
%% and nothing can interrupt it. Bound each number here, before the client or
%% the ledger has to write it. 8192 bits are 2466 digits.
delivery_short(N) when is_integer(N) -> N bsr 8192 =:= 0 orelse N bsr 8192 =:= -1;
delivery_short([Head|Tail]) -> delivery_short(Head) andalso delivery_short(Tail);
delivery_short(Term) when is_tuple(Term) -> delivery_short(tuple_to_list(Term));
delivery_short(_) -> true.

delivery_child(Question) ->
    Port = open_port({spawn_executable,os:find_executable("erl")},[
        {args,["-noinput","-boot","no_dot_erlang","-eval",?AIV_CHILD]},
        {cd,"/"},{env,delivery_env()},stream,binary,exit_status,eof,hide]),
    {os_pid,Pid} = erlang:port_info(Port,os_pid),
    %% A child that dies while it is written to must not take this process along.
    Ref = erlang:monitor(port,Port),
    true = unlink(Port),
    %% One command never waits for the reader. A second one could.
    true = port_command(Port,[persistent_term:get(delivery_program),<<(byte_size(Question)):32>>,Question]),
    Answer = delivery_wait(Port,Ref,erlang:monotonic_time(millisecond)+5000,<<>>,open),
    erlang:demonitor(Ref,[flush]),
    try port_close(Port) catch _:_ -> true end,
    case Answer of
        {exit,0,<<Size:32,Bytes:Size/binary>>} -> {ok,Bytes};
        {exit,70,_} -> failed;
        {exit,_,_} -> lost;
        _ ->
            %% shortcut: POSIX kill, add another way to stop it when a host without kill runs deliveries.
            _ = os:cmd("kill -9 " ++ integer_to_list(Pid)),
            case Answer of large -> large; stop -> lost end
    end.

%% Take the bytes and the end of the process in any order. Stop at the first
%% byte or the first millisecond too many.
delivery_wait(Port,Ref,Limit,Bytes,State) ->
    receive
        {Port,{data,More}} when byte_size(Bytes)+byte_size(More) =< ?AIV_ANSWER ->
            delivery_wait(Port,Ref,Limit,<<Bytes/binary,More/binary>>,State);
        {Port,{data,_}} -> large;
        {Port,eof} when is_integer(State) -> {exit,State,Bytes};
        {Port,eof} -> delivery_wait(Port,Ref,Limit,Bytes,ended);
        {Port,{exit_status,Status}} when State =:= ended -> {exit,Status,Bytes};
        {Port,{exit_status,Status}} -> delivery_wait(Port,Ref,Limit,Bytes,Status);
        {'DOWN',Ref,port,_,_} -> stop
    after max(0,Limit-erlang:monotonic_time(millisecond)) -> stop
    end.

%% Remove every variable that this host knows, except what OTP needs to start.
delivery_env() ->
    Keep = ["PATH","HOME","LANG","LC_ALL","LC_CTYPE","SYSTEMROOT","SystemRoot"],
    [{Name,false} || {Name,_} <- os:env(), not lists:member(Name,Keep)]
        ++ [{"ERL_FLAGS","+S 1:1 +A 1"},{"ERL_CRASH_DUMP_SECONDS","0"}].

%% Decoding and validation read bytes that the child chose. Their number, the
%% length of each integer and this heap bound the work, so it always ends. A clock could only blame the
%% program for a busy machine.
delivery_checked(Fun) ->
    %% A value that fails the check is an answer. It must not print an error report.
    {Pid,Ref} = spawn_opt(fun() -> exit(try {checked,Fun()} catch _:_ -> failed end) end,
        [monitor,{max_heap_size,#{size => 4000000,kill => true,error_logger => false}}]),
    receive
        {'DOWN',Ref,process,Pid,{checked,Result}} -> {ok,Result};
        {'DOWN',Ref,process,Pid,_} -> failed
    end.

%% The input of a call is one record of text, integers, truth values and
%% declared tags. Anything else is not an input. A value that has its own type
%% in the program leaves its wrapper here.
delivery_input(Tag,Kinds,Input) when element(1,Input) =:= Tag, tuple_size(Input) =:= length(Kinds)+1 ->
    [_|Values] = tuple_to_list(Input),
    Plain = [delivery_value(Kind,Value) || {Kind,Value} <- lists:zip(Kinds,Values)],
    %% The client accepts a body of 1 MiB. Encoding never makes text shorter.
    true = lists:sum([byte_size(Value) || Value <- Plain, is_binary(Value)]) =< 1048576,
    list_to_tuple([Tag|Plain]).

delivery_value({own,Name,Kind},{Name,Value}) -> delivery_value(Kind,Value);
delivery_value(Kind,Value) -> true = delivery_kind(Kind,Value), Value.

delivery_kind(string,Value) -> is_binary(Value) andalso unicode:characters_to_binary(Value) =:= Value;
delivery_kind(int,Value) -> is_integer(Value);
delivery_kind(bool,Value) -> is_boolean(Value);
delivery_kind({set,Pairs},Value) -> lists:keymember(Value,2,Pairs).

%% The entry's verdict on a conclusion.
delivery_verdict(true) -> commit;
delivery_verdict(false) -> reject;
delivery_verdict(commit) -> commit;
delivery_verdict({reject,Reason}) when is_binary(Reason) -> reject.
