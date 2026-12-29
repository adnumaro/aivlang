//! Observe physical writes in the packaged example, independently of its return values.
mod projects;
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

const CLI: &str = env!("CARGO_BIN_EXE_aivk");

#[test]
fn trace_is_opt_in_and_contains_no_application_data() {
    let run = |trace: bool| {
        let mut cmd = Command::new(CLI);
        cmd.args(["run", "../../examples/intent"])
            .env_remove("AIV_TRACE");
        if trace {
            cmd.env("AIV_TRACE", "1");
        }
        let output = cmd.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        output
    };
    let quiet = run(false);
    assert!(quiet.stderr.is_empty(), "{quiet:?}");
    let traced = run(true);
    assert_eq!(traced.stdout, quiet.stdout);
    assert_eq!(
        String::from_utf8(traced.stderr).unwrap(),
        r#"{"event":"aiv_once","resource":"chapters","operation":"stage","outcome":"applied","wrote":true}
{"event":"aiv_once","resource":"chapters","operation":"commit","outcome":"applied","wrote":true}
{"event":"aiv_once","resource":"chapters","operation":"commit","outcome":"replayed","wrote":false}
{"event":"aiv_once","resource":"chapters","operation":"confirm","outcome":"confirmed","wrote":false}
"#
    );
}

#[test]
fn concurrent_and_sequential_requests_match_physical_writes_and_fail_closed_on_owner_loss() {
    let temp = tempdir().unwrap();
    let example = Path::new("../../examples/intent");
    for file in ["aiv.toml", "src/main.aivl", "src/narrative/publish.aivl"] {
        let dest = temp.path().join(file);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(example.join(file), dest).unwrap();
    }
    projects::copy(&example.join("contracts"), &temp.path().join("contracts"));
    let build = Command::new(CLI)
        .arg("build")
        .arg(temp.path())
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");

    fs::write(temp.path().join("observe.escript"), OBSERVER).unwrap();
    let observed = Command::new("escript")
        .current_dir(temp.path())
        .env_remove("AIV_TRACE")
        .args(["observe.escript", "build/main.escript"])
        .output()
        .unwrap();
    assert!(observed.status.success(), "{observed:?}");
    assert_eq!(String::from_utf8_lossy(&observed.stdout), "ok\n");
    assert!(observed.stderr.is_empty(), "{observed:?}");
}

const OBSERVER: &str = r#"#!/usr/bin/env escript
%%! -noinput +S 2:2
-mode(compile).
-define(STORE, 'aiv@once@chapters').

main([File]) ->
    load(File),
    Parent = self(),
    Starts = race(lists:seq(1, 16), fun(_) -> aiv_rt:observe_once(Parent) end),
    [Owner] = lists:usort([Pid || {_, Pid} <- Starts]),
    Recorder = spawn_link(fun() -> collect([]) end),
    Probe = {Owner, Recorder},
    1 = erlang:trace_pattern({erlang, put, 2}, true, [local]),
    1 = erlang:trace(Owner, true, [call, {tracer, Recorder}]),
    Key = <<"19">>, Id = <<"req-a">>, OtherId = <<"req-b">>,
    Title = <<"First">>, Revised = <<"Second">>,
    Stage = fun(Rev, Value, Writes) ->
        observed(Probe, stage, ?STORE:stage(Key, Rev, Value), Writes)
    end,
    Run = fun(Request, Writes) ->
        observed(Probe, commit, 'aivapp@@narrative@publish':run(Request), Writes)
    end,
    Confirm = fun(Request, Receipt) ->
        observed(Probe, confirm, ?STORE:confirm(Request, Receipt), [])
    end,
    Original = ?STORE:request(Key, 7, Id),
    Duplicate = ?STORE:request(Key, 7, OtherId),
    WrongKey = ?STORE:request(<<"20">>, 7, Id),
    WrongRevision = ?STORE:request(Key, 8, Id),
    Next = ?STORE:request(Key, 8, OtherId),

    {error, invalid} = Stage(0, Title, []),
    {error, invalid} = Run(?STORE:request(Key, 7, <<>>), []),
    {error, missing} = Run(Original, []),
    Draft = #{drafts => #{Key => {7, Title}}, published => #{}, receipts => #{}},
    {ok, nil} = Stage(7, Title, [Draft]),
    {ok, nil} = Stage(7, Title, []),
    {error, conflict} = Stage(7, Revised, []),
    {error, stale} = Stage(6, Title, []),
    {error, stale} = Run(?STORE:request(Key, 6, OtherId), []),

    Published = Draft#{published := #{{Key, 7} => Id}, receipts := #{Id => {Key, 7, Title}}},
    {ok, Receipt} = Run(Original, [Published]),
    {ok, Title} = Confirm(Original, Receipt),
    {error, mismatch} = Confirm(Duplicate, Receipt),
    {error, mismatch} = Confirm(WrongKey, Receipt),
    {error, mismatch} = Confirm(WrongRevision, Receipt),
    {ok, Receipt} = Run(Original, []),
    {error, duplicate} = Run(Duplicate, []),
    {error, conflict} = Run(WrongKey, []),

    Updated = Published#{drafts := #{Key => {8, Revised}}},
    {ok, nil} = Stage(8, Revised, [Updated]),
    {error, stale} = Run(Duplicate, []),
    {error, conflict} = Run(WrongRevision, []),
    {ok, Receipt} = Run(Original, []),
    {ok, Title} = Confirm(Original, Receipt),
    Final = Updated#{published := #{{Key, 7} => Id, {Key, 8} => OtherId},
                     receipts := #{Id => {Key, 7, Title}, OtherId => {Key, 8, Revised}}},
    {ok, Latest} = Run(Next, [Final]),
    {ok, Revised} = Confirm(Next, Latest),
    {error, mismatch} = Confirm(Original, Latest),
    {ok, Receipt} = Run(Original, []),

    concurrent_calls(Probe, Final),
    Owner = aiv_rt:observe_once(off),
    {ok, Receipt} = 'aivapp@@narrative@publish':run(Original),
    [] = take(Probe),
    receive {aiv_once, Event} -> error({unexpected_event, Event}) after 0 -> ok end,

    Ref = monitor(process, Owner),
    exit(Owner, kill),
    receive {'DOWN', Ref, process, Owner, killed} -> ok after 3000 -> error(still_alive) end,
    unavailable(fun() -> ?STORE:stage(Key, 7, Title) end),
    unavailable(fun() -> 'aivapp@@narrative@publish':run(Original) end),
    unavailable(fun() -> ?STORE:confirm(Original, Receipt) end),
    io:put_chars("ok\n").

unavailable(Call) ->
    try Call() of
        Result -> error({unexpected_reply, Result})
    catch exit:aiv_once_unavailable -> ok
    end.

concurrent_calls(Probe, State) ->
    %% Sixteen attempts to stage the same draft result in one physical write.
    A = <<"20">>, B = <<"21">>, Value = <<"Race">>, Shared = <<"shared">>,
    Both = lists:duplicate(8, A) ++ lists:duplicate(8, B),
    {Stages, Staged} = batch(Probe, stage, lists:seq(1, 16),
        fun(_) -> ?STORE:stage(A, 1, Value) end, lists:duplicate(15, replayed)),
    [{ok, nil}] = lists:usort([Reply || {_, Reply} <- Stages]),
    #{drafts := Drafts} = State,
    Staged = State#{drafts := Drafts#{A => {1, Value}}},
    Ready = Staged#{drafts := Drafts#{A => {1, Value}, B => {1, Value}}},
    {ok, nil} = observed(Probe, stage, ?STORE:stage(B, 1, Value), [Ready]),

    %% One ID races for two different targets with identical values.
    Run = fun(K, Id) -> 'aivapp@@narrative@publish':run(?STORE:request(K, 1, Id)) end,
    {Attempts, First} = batch(Probe, commit, Both, fun(K) -> Run(K, Shared) end,
        lists:duplicate(7, replayed) ++ lists:duplicate(8, conflict)),
    [{Winner, Receipt}] = lists:usort([{K, R} || {K, {ok, R}} <- Attempts]),
    [Loser] = [A, B] -- [Winner],
    Attempts = [{K, case K of Winner -> {ok, Receipt}; Loser -> {error, conflict} end}
                || K <- Both],
    #{published := Published, receipts := Receipts} = Ready,
    First = Ready#{published := Published#{{Winner, 1} => Shared},
                   receipts := Receipts#{Shared => {Winner, 1, Value}}},

    %% Distinct IDs race for the same remaining target.
    Ids = [integer_to_binary(N) || N <- lists:seq(1, 16)],
    {Replies, Last} = batch(Probe, commit, Ids, fun(Id) -> Run(Loser, Id) end,
        lists:duplicate(15, duplicate)),
    [{Id, Latest}] = [{I, R} || {I, {ok, R}} <- Replies],
    15 = length([ok || {_, {error, duplicate}} <- Replies]),
    #{published := P, receipts := R} = First,
    Last = First#{published := P#{{Loser, 1} => Id},
                  receipts := R#{Id => {Loser, 1, Value}}},
    Request = ?STORE:request(Loser, 1, Id),
    {ok, Value} = observed(Probe, confirm, ?STORE:confirm(Request, Latest), []),
    {error, mismatch} = observed(Probe, confirm, ?STORE:confirm(Request, Receipt), []).

%% Release all callers only when the whole group is ready.
race(Inputs, Work) ->
    Parent = self(), Start = make_ref(),
    Workers = [spawn_link(fun() ->
        Parent ! {ready, Start},
        receive Start -> Parent ! {Start, self(), Input, Work(Input)} end
    end) || Input <- Inputs],
    [receive {ready, Start} -> ok after 3000 -> error(start_timeout) end || _ <- Workers],
    [Pid ! Start || Pid <- Workers],
    [receive {Start, Pid, Input, Reply} -> {Input, Reply}
     after 3000 -> error(worker_timeout) end || Pid <- Workers].

batch(Probe, Op, Inputs, Work, NoWrites) ->
    Results = race(Inputs, Work),
    [{{aiv_once, <<"chapters">>}, State}] = take(Probe),
    Expected = lists:sort([applied | NoWrites]),
    Expected = lists:sort([outcome(Op) || _ <- Inputs]),
    {Results, State}.

load(File) ->
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    lists:foreach(fun({Path, Bytes}) ->
        Name = list_to_atom(filename:rootname(Path)),
        {module, Name} = code:load_binary(Name, Path, Bytes)
    end, Files).

observed(Probe, Op, Result, States) ->
    Expected = [{{aiv_once, <<"chapters">>}, State} || State <- States],
    Expected = take(Probe),
    Outcome = case {Result, Op, States} of
        {{error, Reason}, _, []} -> Reason;
        {{ok, _}, confirm, []} -> confirmed;
        {{ok, _}, _, []} -> replayed;
        {{ok, _}, _, [_]} -> applied
    end,
    Outcome = outcome(Op),
    Result.

outcome(Op) ->
    receive
        {aiv_once, #{outcome := Outcome} = Event} ->
            Event = #{resource => <<"chapters">>, operation => Op,
                      outcome => Outcome, wrote => Outcome =:= applied},
            Outcome
    after 3000 -> error(missing_event)
    end.

take({Owner, Recorder}) ->
    %% Drain the trace before moving to the next operation, including identical writes.
    Ref = erlang:trace_delivered(Owner),
    receive {trace_delivered, Owner, Ref} -> ok after 3000 -> error(trace_timeout) end,
    Recorder ! {take, self(), Ref},
    receive {Ref, Writes} -> Writes after 3000 -> error(recorder_timeout) end.

collect(Acc) ->
    receive
        {trace, _, call, {erlang, put, [Key, Value]}} ->
            collect([{Key, Value} | Acc]);
        {take, From, Ref} ->
            From ! {Ref, lists:reverse(Acc)},
            collect([])
    end.
"#;
