// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

#![cfg(feature = "server")]
//! Isolated OTP checks against the real session store. No sockets or database.
use std::{env, fs, process};

fn exercise(case: &str) {
    let dir = env::temp_dir().join(format!("aiv-presence-{}-{case}", process::id()));
    fs::create_dir(&dir).unwrap();
    let script = dir.join("presence.escript");
    fs::write(
        &script,
        [
            "#!/usr/bin/env escript\n-mode(compile).\n",
            include_str!("../../../packages/http/ssr_sessions.hrl"),
            "\n",
            include_str!("../../../packages/http/ssr_presence.hrl"),
            PROBE,
        ]
        .concat(),
    )
    .unwrap();
    let output = process::Command::new("escript")
        .env("ERL_FLAGS", "+S 2:2 +A 1")
        .env("ERL_CRASH_DUMP", "/dev/null")
        .arg(&script)
        .arg(case)
        .output();
    fs::remove_file(script).unwrap();
    fs::remove_dir(dir).unwrap();
    let output = output.unwrap();
    // Never echo unexpected runtime output or session material.
    assert!(output.status.success(), "OTP presence check failed: {case}");
    assert!(output.stdout == b"ok\n" && output.stderr.is_empty());
}

#[test]
fn one_cursor_per_session_with_anonymous_scoped_output() {
    exercise("scope");
}

#[test]
fn only_writes_refresh_cursors_and_expired_sessions_disappear() {
    exercise("expiry");
}

#[test]
fn concurrent_admissions_share_one_slot_and_expiry_reclaims_capacity() {
    exercise("capacity");
}

#[test]
fn the_first_32_live_peers_are_stable_and_exclude_the_viewer() {
    exercise("order");
}

#[test]
fn a_stalled_session_store_does_not_block_updates_or_logout() {
    exercise("stall");
}

#[test]
fn presence_is_bound_to_the_listener_and_discards_late_updates() {
    exercise("lifetime");
}

const PROBE: &str = r#"
main([Case]) ->
    process_flag(sensitive, true),
    try
        Time = atomics:new(1, []),
        Clock = fun() -> atomics:get(Time, 1) end,
        ok = case Case of
            "lifetime" ->
                ok = ssr_sessions_start(),
                lifetime();
            _ ->
                ok = ssr_sessions_start(Clock),
                ok = ssr_presence_start(Clock),
                case Case of
                    "scope" -> scope();
                    "expiry" -> expiry(Time);
                    "capacity" -> capacity(Time);
                    "order" -> order();
                    "stall" -> stall()
                end
        end,
        io:put_chars("ok\n")
    catch _:_ -> halt(1) end.

session() ->
    Person = crypto:hash(sha256, integer_to_binary(erlang:unique_integer())),
    {ok, Id, _} = ssr_sessions_new(binary:encode_hex(Person, lowercase)),
    Id.

publish(Id, N) -> ssr_presence_put(Id, <<"note">>, 1, 2, <<"body">>, N, N + 2).
peers(Id) -> ssr_presence_list(Id, <<"note">>, 1, 2).
alias_of(#{<<"user">> := Alias}) -> Alias.

scope() ->
    A = session(),
    B = session(),
    ok = publish(A, 1),
    [] = peers(A),
    [Peer] = peers(B),
    Alias = alias_of(Peer),
    match = re:run(Alias, <<"\\A[0-9a-f]{16}\\z">>, [{capture, none}]),
    Peer = #{<<"user">> => Alias, <<"field">> => <<"body">>, <<"start">> => 1, <<"end">> => 3},
    {ok, Digest, Secret} = ssr_sessions_get(A),
    nomatch = binary:match(iolist_to_binary(json:encode(Peer)), [A, B, Digest, Secret]),
    [] = ssr_presence_list(B, <<"other">>, 1, 2),
    [] = ssr_presence_list(B, <<"note">>, 3, 2),
    [] = ssr_presence_list(B, <<"note">>, 1, 3),
    full = publish(<<>>, 1),
    full = publish(A, -1),
    full = ssr_presence_put(A, <<"note">>, 1, 2, <<"body">>, 9, 8),
    full = ssr_presence_put(A, <<"note">>, 1, 2, <<"not a field">>, 0, 0),
    full = ssr_presence_put(A, <<"note">>, 1, 2, A, 0, 0),
    [Peer] = peers(B),
    ok = ssr_presence_put(A, <<"other">>, 3, 4, <<"title">>, 0, 0),
    [] = peers(B),
    [#{<<"user">> := Alias, <<"field">> := <<"title">>}] = ssr_presence_list(B, <<"other">>, 3, 4),
    ok = ssr_presence_put(A, <<"other">>, 3, 4, <<>>, 0, 0),
    [] = ssr_presence_list(B, <<"other">>, 3, 4),
    ok = publish(A, 1),
    ok = publish(B, 1),
    [Peer] = peers(B),
    [Other] = peers(A),
    true = alias_of(Other) =/= Alias,
    ok = ssr_presence_drop(A),
    [] = peers(B),
    [Other] = peers(A),
    ok.

expiry(Time) ->
    A = session(),
    B = session(),
    ok = publish(A, 0),
    atomics:put(Time, 1, 5999),
    [Peer] = peers(B),
    ok = publish(B, 2),
    atomics:put(Time, 1, 6000),
    [] = peers(B),
    [_] = peers(A),
    ok = publish(A, 0),
    [Peer] = peers(B),
    atomics:put(Time, 1, 11998),
    ok = publish(B, 4),
    atomics:put(Time, 1, 12000),
    [#{<<"start">> := 4}] = peers(A),
    [] = peers(B),
    atomics:put(Time, 1, 899999),
    C = session(),
    ok = publish(A, 0),
    [Peer] = peers(C),
    atomics:put(Time, 1, 900000),
    [] = peers(C),
    ok.

%% Synthetic handles isolate the cursor limit from the session store's own cap.
capacity(Time) ->
    [ok = publish(<<N:512>>, 0) || N <- lists:seq(1, 1023)],
    Parent = self(),
    [spawn_link(fun() -> Parent ! {admit, publish(<<N:512>>, 0)} end)
     || N <- lists:seq(1024, 1055)],
    Replies = [receive {admit, R} -> R after 2000 -> error(timeout) end
               || _ <- lists:seq(1, 32)],
    1 = length([ok || ok <- Replies]),
    31 = length([full || full <- Replies]),
    ok = publish(<<1:512>>, 1),
    full = publish(<<0:512>>, 0),
    ok = ssr_presence_drop(<<1:512>>),
    ok = publish(<<0:512>>, 0),
    atomics:put(Time, 1, 5999),
    full = publish(<<1:512>>, 1),
    atomics:put(Time, 1, 6000),
    ok = publish(<<1:512>>, 1),
    ok.

order() ->
    Viewer = session(),
    Ids = [session() || _ <- lists:seq(1, 42)],
    [ok = publish(Id, N) || {N, Id} <- lists:enumerate(Ids)],
    First = peers(Viewer),
    32 = length(First),
    Names = lists:map(fun alias_of/1, First),
    Names = lists:usort(Names),
    [ok = publish(Id, N) || {N, Id} <- lists:reverse(lists:enumerate(Ids))],
    First = peers(Viewer),
    [Top | Rest] = First,
    Id = lists:nth(maps:get(<<"start">>, Top), Ids),
    Without = peers(Id),
    32 = length(Without),
    Rest = lists:sublist(Without, 31),
    false = lists:member(Top, Without),
    ok = ssr_sessions_drop(Id),
    Without = peers(Viewer),
    ok.

stall() ->
    A = session(),
    B = session(),
    ok = publish(A, 0),
    Store = whereis(aiv_ssr_sessions),
    Parent = self(),
    %% Resume a pending read only after removing its original candidate.
    true = erlang:suspend_process(Store),
    try
        spawn_link(fun() -> Parent ! {pending, peers(B)} end),
        wait_for_call(Store, 200),
        ok = publish(B, 3),
        ok = ssr_presence_drop(A)
    after erlang:resume_process(Store) end,
    receive {pending, []} -> ok after 600 -> error(timeout) end,
    true = erlang:suspend_process(Store),
    try
        spawn_link(fun() -> Parent ! {listed, peers(A)} end),
        wait_for_call(Store, 200),
        ok = publish(B, 4),
        receive {listed, []} -> ok after 600 -> error(timeout) end
    after erlang:resume_process(Store) end,
    [] = peers(B),
    [#{<<"start">> := 4}] = peers(A),
    ok.

wait_for_call(_, 0) -> error(no_call);
wait_for_call(Store, N) ->
    case process_info(Store, message_queue_len) of
        {message_queue_len, 0} -> timer:sleep(1), wait_for_call(Store, N - 1);
        _ -> ok
    end.

lifetime() ->
    A = session(),
    B = session(),
    full = publish(A, 1),
    [] = peers(B),
    Parent = self(),
    Listener = spawn_link(fun() ->
        ok = ssr_presence_start(),
        Parent ! {ready, whereis(aiv_ssr_presence)},
        receive stop -> ok end
    end),
    Store = receive {ready, Pid} -> Pid after 2000 -> error(timeout) end,
    Ref = monitor(process, Store),
    try ssr_presence_start() of
        ok -> error(unexpected_replacement)
    catch error:ssr_presence_unavailable -> ok end,
    ok = publish(A, 1),
    [Peer] = peers(B),
    true = erlang:suspend_process(Store),
    try
        full = publish(B, 2),
        ok = ssr_presence_drop(A)
    after erlang:resume_process(Store) end,
    [] = peers(A),
    [] = peers(B),
    ok = publish(A, 1),
    [Peer] = peers(B),
    Listener ! stop,
    receive {'DOWN', Ref, process, Store, normal} -> ok after 2000 -> error(timeout) end,
    ok = ssr_presence_start(),
    [] = peers(B),
    ok = publish(A, 1),
    [New] = peers(B),
    true = alias_of(Peer) =/= alias_of(New),
    ok.
"#;
