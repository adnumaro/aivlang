%% Application code never runs in the process that holds the credentials, the
%% connections and the queue. Each operation runs in a new operating system
%% process that starts with only the settings OTP needs. It receives the
%% operation and its arguments in a private directory and leaves one term
%% there. Check is the host's own validation of that term.
%% failed is the program's own answer: its operation stopped, ran too long or
%% returned another type. lost means that no process gave a usable answer. It
%% is tried once more first, because it can be the machine's fault.
delivery_apply(Operation,Arguments,Check) -> delivery_apply(Operation,Arguments,Check,2).

delivery_apply(_,_,_,0) -> lost;
delivery_apply({Module,Function} = Operation,Arguments,Check,Tries) ->
    case try delivery_child(term_to_binary({Module,Function,Arguments})) catch _:_ -> lost end of
        {ok,Bytes} -> delivery_checked(fun() -> Check(binary_to_term(Bytes,[safe])) end);
        failed -> failed;
        _ -> delivery_apply(Operation,Arguments,Check,Tries-1)
    end.

delivery_child(Request) ->
    Home = filename:dirname(filename:absname(escript:script_name())),
    Dir = filename:join(Home,"apply-" ++ integer_to_list(erlang:unique_integer([positive]))),
    ok = file:make_dir(Dir),
    try
        ok = file:write_file(filename:join(Dir,"request"),Request),
        Port = open_port({spawn_executable,os:find_executable("escript")},[
            {args,[filename:join(Home,"apply.escript"),filename:join(Home,"program.escript")]},
            {cd,Dir},{env,delivery_env()},exit_status,stderr_to_stdout,binary,hide]),
        case delivery_wait(Port,erlang:monotonic_time(millisecond)+5000) of
            0 ->
                {ok,File} = file:open(filename:join(Dir,"result"),[read,binary,raw]),
                {ok,Bytes} = file:read(File,2097153),
                ok = file:close(File),
                true = byte_size(Bytes) =< 2097152,
                {ok,Bytes};
            70 -> failed;
            _ -> lost
        end
    after
        file:del_dir_r(Dir)
    end.

%% Nothing that the child prints is read.
delivery_wait(Port,Limit) ->
    receive
        {Port,{exit_status,Status}} -> Status;
        {Port,{data,_}} -> delivery_wait(Port,Limit)
    after max(0,Limit-erlang:monotonic_time(millisecond)) ->
        {os_pid,Pid} = erlang:port_info(Port,os_pid),
        try port_close(Port) catch _:_ -> true end,
        %% shortcut: POSIX kill, add another way to stop it when a host without kill runs deliveries.
        _ = os:cmd("kill -9 " ++ integer_to_list(Pid)),
        lost
    end.

%% Remove every variable that this host knows, except what OTP needs to start.
delivery_env() ->
    Keep = ["PATH","HOME","LANG","LC_ALL","LC_CTYPE","TMPDIR","TMP","TEMP","SYSTEMROOT","SystemRoot"],
    [{Name,false} || {Name,_} <- os:env(), not lists:member(Name,Keep)]
        ++ [{"ERL_FLAGS","+S 1:1 +A 1"},{"ERL_CRASH_DUMP_SECONDS","0"}].

%% Decoding and validation read bytes that the child chose. Bound them too.
delivery_checked(Fun) ->
    %% A value that fails the check is an answer. It must not print an error report.
    {Pid,Ref} = spawn_opt(fun() -> exit(try {checked,Fun()} catch _:_ -> failed end) end,
        [monitor,{max_heap_size,#{size => 4000000,kill => true,error_logger => false}}]),
    receive
        {'DOWN',Ref,process,Pid,{checked,Result}} -> {ok,Result};
        {'DOWN',Ref,process,Pid,_} -> failed
    after 1000 ->
        exit(Pid,kill),
        receive {'DOWN',Ref,process,Pid,_} -> failed end
    end.

%% The input of a call is one record of text, integers, truth values and
%% declared tags. Anything else is not an input. A value that has its own type
%% in the program leaves its wrapper here.
delivery_input(Tag,Kinds,Input) when element(1,Input) =:= Tag, tuple_size(Input) =:= length(Kinds)+1 ->
    [_|Values] = tuple_to_list(Input),
    list_to_tuple([Tag|[delivery_value(Kind,Value) || {Kind,Value} <- lists:zip(Kinds,Values)]]).

delivery_value({own,Name,Kind},{Name,Value}) -> delivery_value(Kind,Value);
delivery_value(Kind,Value) -> true = delivery_kind(Kind,Value), Value.

delivery_kind(string,Value) -> is_binary(Value) andalso unicode:characters_to_binary(Value) =:= Value;
delivery_kind(int,Value) -> is_integer(Value);
delivery_kind(bool,Value) -> is_boolean(Value);
delivery_kind({set,Pairs},Value) -> lists:keymember(Value,2,Pairs).
