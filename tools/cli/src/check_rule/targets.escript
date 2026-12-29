#!/usr/bin/env escript
-mode(compile).

%% Run the generated cases on OTP. Each case has an Erlang process of its own,
%% with its own heap and its own output file, so none can reach another. The
%% arguments are the directory of the modules and the cases to run. A case
%% whose status file is missing did not end. The Kit runs it again alone.
%% Standard input is the Kit's hold. When it closes the Kit is gone. Until then
%% it brings empty lines.
main([Modules | Wanted]) ->
    spawn(fun() -> hold(io:get_line("")) end),
    logger:set_primary_config(level, none),
    code:del_path("."),
    {ok, All} = file:consult(filename:join(Modules, "cases")),
    Cases = [Case || {I, _, _} = Case <- All, lists:member(integer_to_list(I), Wanted)],
    ok = file:write_file("started", <<>>),
    Needed = lists:usort(lists:append([Names || {_, _, Names} <- Cases])),
    each(fun(Name) -> load(filename:join(Modules, atom_to_list(Name))) end, Needed),
    each(fun run/1, Cases).

hold(eof) -> halt(1);
hold(_) -> hold(io:get_line("")).

each(Do, Items) ->
    Queue = list_to_tuple(Items),
    Next = atomics:new(1, []),
    Workers = [spawn_monitor(fun() -> work(Do, Queue, Next) end) || _ <- lists:seq(1, 4)],
    [receive {'DOWN', Ref, process, Pid, _} -> ok end || {Pid, Ref} <- Workers],
    ok.

work(Do, Queue, Next) ->
    case atomics:add_get(Next, 1, 1) of
        I when I > tuple_size(Queue) -> ok;
        I -> Do(element(I, Queue)), work(Do, Queue, Next)
    end.

load(File) ->
    case compile:file(File, [binary, deterministic, return_errors]) of
        {ok, Name, Beam} -> {module, Name} = code:load_binary(Name, File, Beam);
        _ -> failed
    end.

run({I, Entry, Names}) ->
    Name = integer_to_list(I),
    Status = case [M || M <- Names, code:is_loaded(M) =:= false] of
        [] ->
            {ok, Out} = file:open(Name ++ ".out",
                [write, {encoding, utf8}, {delayed_write, 1048576, 2000}]),
            End = watch(Out, Entry),
            ok = file:close(Out),
            End;
        [Missing | _] -> ["Erlang refused ", atom_to_list(Missing)]
    end,
    ok = file:write_file(Name ++ ".part", unicode:characters_to_binary(Status)),
    ok = file:rename(Name ++ ".part", Name ++ ".status").

%% 512 MiB, four times what the ARM64 program has.
watch(Out, Entry) ->
    Heap = #{size => 67108864, kill => true, error_logger => false,
             include_shared_binaries => true},
    {Pid, Ref} = spawn_opt(fun() -> group_leader(Out, self()), Entry:main() end,
        [monitor, {max_heap_size, Heap}]),
    case wait(Pid, Ref) of
        %% A print whose output has ended is lost, and the rule goes on.
        "0" -> case is_process_alive(Out) of true -> "0"; false -> "failed write" end;
        End -> End
    end.

%% Count work and not time. A busy machine must not end a rule that ends.
wait(Pid, Ref) ->
    receive
        {'DOWN', Ref, process, Pid, normal} -> "0";
        {'DOWN', Ref, process, Pid, killed} -> "limit of 512 MiB of memory";
        {'DOWN', Ref, process, Pid, {Reason, Stack}} when is_list(Stack) ->
            %% A pure rule prints nothing, so a failed write is never its own.
            case [Name || {aiv_rt, Name = println, _, _} <- Stack] of
                [] -> stopped(Reason);
                _ -> "failed write"
            end;
        {'DOWN', Ref, process, Pid, Reason} -> stopped(Reason)
    after 100 ->
        Pids = working(Pid),
        case work(Pids) of
            Work when Work > 4000000000 ->
                erlang:demonitor(Ref, [flush]),
                [exit(One, kill) || One <- Pids],
                "limit of 4,000,000,000 reductions";
            _ -> wait(Pid, Ref)
        end
    end.

%% The rule and the processes that compute a value for it. The rule does no work while it
%% waits for one of them.
working(Pid) ->
    Waits = case process_info(Pid, monitors) of {_, All} -> All; undefined -> [] end,
    [Pid | lists:append([working(Other) || {process, Other} <- Waits,
        process_info(Other, {dictionary, aiv_value}) =/= {{dictionary, aiv_value}, undefined}])].

work(Pids) ->
    lists:sum([Work || Pid <- Pids, {_, Work} <- [process_info(Pid, reductions)]]).

stopped(Reason) -> ["error ", string:slice(io_lib:format("~0tp", [Reason]), 0, 200)].
