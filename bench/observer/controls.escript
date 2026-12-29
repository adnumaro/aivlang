#!/usr/bin/env escript
%%! +S 1:1 +A 1 -no_dot_erlang
%% Challenge the real signing and delivery commands on a disposable copy
%% of a public calibration. Never use the original signing key.
-mode(compile).

main([Source, Work]) ->
    Public = list_to_binary(sha(read("bench/observer/public.jsonl"))),
    #{<<"input">> := Public} = Frozen = json:decode(read(at(Source,"freeze.json"))),
    ok = file:make_dir(Work),
    ok = file:change_mode(Work, 8#700),
    Key = at(Work,"test-authority"),
    true = operator(["keygen",Key]),
    Run = at(Work,"run"),
    ok = filelib:ensure_dir(at(Run,"candidate/build/document.escript")),
    ok = filelib:ensure_dir(at(Run,"candidate/src/document.aivl")),
    lists:foreach(fun(F) ->
        {ok,_} = file:copy(at(Source,F),at(Run,F))
    end, ["evaluator","candidate/build/document.escript","candidate/aiv.toml",
          "candidate/src/domain.aivl","candidate/src/document.aivl"]),
    Authority = list_to_binary(sha(read(Key ++ ".pub"))),
    Pin = save(Run,"freeze.json",Frozen#{<<"authority">> := Authority}),
    Schedule = json:decode(read(at(Source,"started.json"))),
    Start = save(Run,"started.json",Schedule#{<<"pin">> := list_to_binary(Pin)}),
    Input = json:decode(read(at(Source,"report.json"))),
    Report = Input#{<<"pin">> := list_to_binary(Pin), <<"authority">> := Authority,
                    <<"started">> := list_to_binary(Start)},
    Approve = fun(R) ->
        Digest = save(Run,"report.json",R),
        {operator(["approve",Run,Key,Pin,Digest]), Digest}
    end,
    Signature = at(Run,"approval.sig"),
    %% Prove that the fixture is signable before attempting each mutation
    %% with a freshly computed digest and no pre-existing signature.
    {true, Original} = Approve(Report),
    ok = file:delete(Signature),
    [First | Rest] = maps:get(<<"cases">>, Report),
    [Read, Denial, Commit | More] = maps:get(<<"observations">>, First),
    WithCase = fun(C) -> Report#{<<"cases">> := [C | Rest]} end,
    WithEvents = fun(E) -> WithCase(First#{<<"observations">> := E}) end,
    WithCommit = fun(C) -> WithEvents([Read,Denial,C | More]) end,
    Bad = [
        Report#{<<"cases">> := []}, Report#{<<"evaluator">> := Authority},
        Report#{<<"started">> := Authority}, Report#{<<"program">> := Authority},
        Report#{<<"kit">> := Authority}, Report#{<<"policy">> := #{}},
        Report#{<<"target">> := #{}}, Report#{<<"input">> := Authority},
        WithCase(First#{<<"epoch">> := 2}), WithCase(First#{<<"rows">> := 0}),
        WithCase(First#{<<"stable">> := false}), WithCase(First#{<<"live">> := false}),
        WithCase(First#{<<"audit">> := false}), WithEvents([]),
        WithEvents([Read,Denial | More]),
        WithEvents([Read,Denial#{<<"status">> := 200},Commit | More]),
        WithCommit(maps:with([<<"step">>,<<"ok">>,<<"key">>],Commit)),
        WithCommit(Commit#{<<"key">> := <<"b">>}),
        WithCommit(Commit#{<<"history">> := <<"unchanged">>}),
        WithCommit(Commit#{<<"target_append">> := false}),
        WithCommit(Commit#{<<"receipt">> := false}),
        WithCommit(maps:remove(<<"missing_write_rejected">>,Commit)),
        WithCommit(maps:remove(<<"response">>,Commit)),
        WithCommit(maps:remove(<<"owner">>,Commit)),
        WithCommit(maps:remove(<<"retry">>,Commit))
    ],
    lists:foreach(fun(Mutant) ->
        {false,_} = Approve(Mutant),
        false = filelib:is_file(Signature)
    end,Bad),
    Started = at(Run,"started.json"),
    ok = file:rename(Started, Started ++ ".saved"),
    {false,Original} = Approve(Report),
    ok = file:rename(Started ++ ".saved", Started),
    {true,Original} = Approve(Report),
    Dest = at(Work,"release.escript"),
    Deliver = fun(Pub) -> operator(["deliver",Run,Pub,Pin,Original,Dest]) end,
    Other = at(Work,"other"),
    true = operator(["keygen",Other]),
    false = Deliver(Other ++ ".pub"),
    Pub = Key ++ ".pub",
    Sig = read(Signature),
    ok = file:write_file(Signature, <<0:512>>),
    false = Deliver(Pub),
    ok = file:write_file(Signature, Sig),
    File = at(Run,"candidate/build/document.escript"),
    Bytes = read(File),
    ok = file:write_file(File, <<"substitution">>),
    false = Deliver(Pub),
    false = filelib:is_file(Dest),
    ok = file:write_file(File,Bytes),
    true = Deliver(Pub),
    Bytes = read(Dest),
    false = Deliver(Pub),
    _ = save(Run,"discrepancy.json",#{<<"error">> => <<"ReceiptConflict">>}),
    false = operator(["deliver",Run,Pub,Pin,Original,Dest ++ ".blocked"]),
    false = filelib:is_file(Dest ++ ".blocked"),
    ok = file:delete(Key),
    ok = file:delete(Other),
    io:format("Rejected ~B recomputed reports, missing start, wrong authority, invalid signature, changed package, overwrite and recorded discrepancy.~n",[length(Bad)]).

operator(Args) ->
    Port = open_port({spawn_executable,os:find_executable("escript")},
        [exit_status,use_stdio,stderr_to_stdout,{args,["bench/observer/operator.escript"|Args]}]),
    wait(Port).
wait(Port) ->
    receive
        {Port,{data,_}} -> wait(Port);
        {Port,{exit_status,Code}} when Code =:= 0; Code =:= 1 -> Code =:= 0
    after 30000 -> error(timeout)
    end.

save(Dir,File,Value) ->
    Bytes = json:encode(Value),
    ok = file:write_file(at(Dir,File),Bytes),
    sha(Bytes).
sha(B) -> binary_to_list(binary:encode_hex(crypto:hash(sha256,B), lowercase)).
at(Dir,File) -> filename:join(Dir,File).
read(File) -> {ok,B} = file:read_file(File), B.
