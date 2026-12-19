#!/usr/bin/env escript
%%! -noinput +S 2:2
%% Observe the real BEAM calls separately from the candidate's return value.
-mode(compile).

main([Target, Function, Inputs]) ->
    load(Target),
    {module, aiv_rt} = code:ensure_loaded(aiv_rt),
    {module, submission} = code:ensure_loaded(submission),
    Op = list_to_existing_atom(Function),
    {ok, Raw} = file:read_file(Inputs),
    Recorder = spawn(fun() -> collect([]) end),
    1 = erlang:trace_pattern({aiv_rt, put_value, 2}, true, [local]),
    1 = erlang:trace(self(), true, [call, {tracer, Recorder}]),
    Results = [run(Case, Op, Recorder) || Case <- json:decode(Raw)],
    io:put_chars([json:encode(Results), "\n"]).

load("native") ->
    true = code:add_patha("build/dev/erlang/pilot/ebin");
load(File) ->
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    lists:foreach(fun({Path, Bytes}) ->
        Name = list_to_atom(filename:rootname(Path)),
        {module, Name} = code:load_binary(Name, Path, Bytes)
    end, Files).

run(#{<<"seed">> := Seed, <<"args">> := Steps}, Op, Recorder) ->
    [erase(Key) || {aiv_store, _} = Key <- get_keys()],
    maps:foreach(fun aiv_rt:put_value/2, Seed),
    SeedWrites = take(Recorder),
    true = lists:sort(SeedWrites) =:= lists:sort([[K,V] || {K,V} <- maps:to_list(Seed)]),
    [begin
         Response = apply(submission, Op, Args),
         [Response, take(Recorder)]
     end || Args <- Steps].

take(Recorder) ->
    %% Ensure all trace events have reached the recorder before requesting a batch.
    Ref = erlang:trace_delivered(self()),
    receive {trace_delivered, _, Ref} -> ok after 3000 -> error(trace_timeout) end,
    Recorder ! {take, self(), Ref},
    receive {Ref, Batch} -> Batch after 3000 -> error(recorder_timeout) end.

collect(Acc) ->
    receive
        {trace, _, call, {aiv_rt, put_value, [Key, Value]}} ->
            collect([[Key, Value] | Acc]);
        {take, From, Ref} ->
            From ! {Ref, lists:reverse(Acc)},
            collect([])
    end.
