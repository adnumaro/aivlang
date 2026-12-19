//! Observe physical writes in the packaged example, independently of its return values.
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

#[test]
fn retries_and_rejections_do_not_write_and_receipts_match_only_their_request() {
    let temp = tempdir().unwrap();
    let example = Path::new("examples/intent");
    for file in ["aiv.toml", "src/main.aivl", "src/narrative/publish.aivl"] {
        let dest = temp.path().join(file);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(example.join(file), dest).unwrap();
    }
    let build = Command::new(env!("CARGO_BIN_EXE_aivk"))
        .arg("build")
        .arg(temp.path())
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");

    fs::write(temp.path().join("observe.escript"), OBSERVER).unwrap();
    let observed = Command::new("escript")
        .current_dir(temp.path())
        .args(["observe.escript", "build/main.escript"])
        .output()
        .unwrap();
    assert!(observed.status.success(), "{observed:?}");
    assert_eq!(observed.stdout, b"ok\n");
}

const OBSERVER: &str = r#"#!/usr/bin/env escript
%%! -noinput +S 2:2
-mode(compile).
-define(STORE, 'aiv@once@chapters').

main([File]) ->
    load(File),
    Recorder = spawn(fun() -> collect([]) end),
    1 = erlang:trace_pattern({erlang, put, 2}, true, [local]),
    1 = erlang:trace(self(), true, [call, {tracer, Recorder}]),
    Key = <<"19">>, Id = <<"req-a">>, OtherId = <<"req-b">>,
    Title = <<"First">>, Revised = <<"Second">>,
    Stage = fun(Rev, Value, Writes) ->
        observed(Recorder, ?STORE:stage(Key, Rev, Value), Writes)
    end,
    Run = fun(Request, Writes) ->
        observed(Recorder, 'narrative@publish':run(Request), Writes)
    end,
    Confirm = fun(Request, Receipt) ->
        observed(Recorder, ?STORE:confirm(Request, Receipt), [])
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
    io:put_chars("ok\n").

load(File) ->
    {ok, Sections} = escript:extract(File, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    lists:foreach(fun({Path, Bytes}) ->
        Name = list_to_atom(filename:rootname(Path)),
        {module, Name} = code:load_binary(Name, Path, Bytes)
    end, Files).

observed(Recorder, Result, States) ->
    %% Drain the trace before moving to the next operation, including identical writes.
    Ref = erlang:trace_delivered(self()),
    receive {trace_delivered, _, Ref} -> ok after 3000 -> error(trace_timeout) end,
    Recorder ! {take, self(), Ref},
    Expected = [{{aiv_once, <<"chapters">>}, State} || State <- States],
    receive
        {Ref, Expected} -> Result;
        {Ref, Actual} -> error({unexpected_writes, Result, Expected, Actual})
    after 3000 -> error(recorder_timeout)
    end.

collect(Acc) ->
    receive
        {trace, _, call, {erlang, put, [Key, Value]}} ->
            collect([{Key, Value} | Acc]);
        {take, From, Ref} ->
            From ! {Ref, lists:reverse(Acc)},
            collect([])
    end.
"#;
