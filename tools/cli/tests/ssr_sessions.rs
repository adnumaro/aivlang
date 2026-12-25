// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: 2026 Aiv contributors

#![cfg(feature = "server")]
//! Run the HTTP session fragment in a fresh OTP VM without sockets or a database.
use std::fs;

fn exercise(case: &str) {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("sessions.escript");
    fs::write(
        &script,
        [
            "#!/usr/bin/env escript\n-mode(compile).\n",
            include_str!("../../../packages/http/ssr_sessions.hrl"),
            PROBE,
        ]
        .concat(),
    )
    .unwrap();
    let output = aivlang::beam_command("escript", &[])
        .env("ERL_FLAGS", "+S 2:2 +A 1")
        .env("ERL_CRASH_DUMP", "/dev/null")
        .arg(script)
        .arg(case)
        .output()
        .unwrap();
    // Never echo a runtime exception or unexpected session material.
    assert!(output.status.success(), "OTP session check failed: {case}");
    assert!(output.stdout == b"ok\n" && output.stderr.is_empty());
}

#[test]
fn sessions_are_private_to_one_listener_lifetime() {
    exercise("lifetime");
}

#[test]
fn reads_do_not_refresh_the_absolute_deadline() {
    exercise("expiry");
}

#[test]
fn concurrent_admissions_share_one_final_slot() {
    exercise("capacity");
}

#[test]
fn timeout_refuses_admission_and_preserves_a_queued_revocation() {
    exercise("timeout");
}

#[test]
#[ignore = "audit: one person can take every session"]
fn one_person_leaves_sessions_for_others() {
    exercise("share");
}

const PROBE: &str = r#"
main([Case]) ->
    process_flag(sensitive, true),
    try
        Digest = binary:encode_hex(crypto:hash(sha256, <<"synthetic">>), lowercase),
        ok = case Case of
            "lifetime" -> lifetime(Digest);
            "expiry" -> expiry(Digest);
            "capacity" -> capacity(Digest);
            "timeout" -> timeout(Digest);
            "share" -> share(Digest)
        end,
        io:put_chars("ok\n")
    catch _:_ -> halt(1) end.

lifetime(Digest) ->
    full = ssr_sessions_new(Digest),
    missing = ssr_sessions_get(Digest),
    ok = ssr_sessions_drop(Digest),
    Test = self(),
    Listener = spawn_link(fun() ->
        ok = ssr_sessions_start(),
        Store = whereis(aiv_ssr_sessions),
        {links, Links} = process_info(self(), links),
        true = lists:member(Store, Links),
        Test ! {ready, Store},
        receive stop -> ok end
    end),
    Store = receive {ready, Pid} -> Pid after 3000 -> error(start) end,
    Ref = monitor(process, Store),
    [full = ssr_sessions_new(Bad) || Bad <- [undefined, <<>>, binary:copy(<<"a">>, 63),
        binary:copy(<<"a">>, 65), binary:copy(<<"A">>, 64), binary:copy(<<"x">>, 64)]],
    Buffer = <<Digest/binary, 0:8192>>,
    {ok, Id, Secret} = ssr_sessions_new(binary:part(Buffer, 0, 64)),
    {ok, Stored, Secret} = ssr_sessions_get(Id),
    Digest = Stored,
    64 = binary:referenced_byte_size(Stored),
    try ssr_sessions_start() of
        ok -> error(unexpected_replacement)
    catch error:ssr_sessions_unavailable -> ok end,
    {ok, Digest, Secret} = ssr_sessions_get(Id),
    missing = ssr_sessions_get(<<Id/binary, 0>>),
    missing = ssr_sessions_get(undefined),
    ok = ssr_sessions_drop(undefined),
    Listener ! stop,
    receive {'DOWN', Ref, process, Store, normal} -> ok after 3000 -> error(stop) end,
    ok = ssr_sessions_start(),
    missing = ssr_sessions_get(Id),
    ok.

%% Only this VM has access to the injected monotonic clock.
clock() ->
    Time = atomics:new(1, []),
    ok = ssr_sessions_start(fun() -> atomics:get(Time, 1) end),
    Time.

expiry(Digest) ->
    Time = clock(),
    {ok, A, First} = ssr_sessions_new(Digest),
    atomics:put(Time, 1, 200),
    {ok, B, Second} = ssr_sessions_new(Digest),
    atomics:put(Time, 1, 899999),
    {ok, Digest, First} = ssr_sessions_get(A),
    atomics:put(Time, 1, 900000),
    missing = ssr_sessions_get(A),
    {ok, Digest, Second} = ssr_sessions_get(B),
    atomics:put(Time, 1, 900200),
    missing = ssr_sessions_get(B),
    ok.

race(Jobs) ->
    Parent = self(),
    Ref = make_ref(),
    Workers = [spawn_link(fun() ->
        process_flag(sensitive, true),
        Parent ! {Ref, ready},
        receive Ref -> Parent ! {Ref, self(), Job()} end
    end) || Job <- Jobs],
    [receive {Ref, ready} -> ok after 3000 -> error(start) end || _ <- Workers],
    [Pid ! Ref || Pid <- Workers],
    [receive {Ref, Pid, Result} -> Result after 3000 -> error(reply) end || Pid <- Workers].

fill(Digest, Count) ->
    [begin
         {ok, Id, Secret} = ssr_sessions_new(Digest),
         64 = byte_size(Id),
         match = re:run(Id, <<"^[0-9a-f]{64}$">>, [{capture, none}]),
         32 = byte_size(Secret),
         true = binary:decode_hex(Id) =/= Secret,
         {Id, Secret}
     end || _ <- lists:seq(1, Count)].

capacity(Digest) ->
    Time = clock(),
    Entries = fill(Digest, 1023),
    Replies = race(lists:duplicate(32, fun() -> ssr_sessions_new(Digest) end)),
    31 = length([full || full <- Replies]),
    [{Winner, Key}] = [{Id, Secret} || {ok, Id, Secret} <- Replies],
    All = [{Winner, Key} | Entries],
    1024 = length(lists:usort([I || {I, _} <- All])),
    1024 = length(lists:usort([K || {_, K} <- All])),
    [{ok, Digest, K} = ssr_sessions_get(I) || {I, K} <- All],
    ok = ssr_sessions_drop(Winner),
    ok = ssr_sessions_drop(Winner),
    missing = ssr_sessions_get(Winner),
    atomics:put(Time, 1, 1),
    {ok, Later, LaterKey} = ssr_sessions_new(Digest),
    full = ssr_sessions_new(Digest),
    %% Reclaim all expired entries on admission without a prior read.
    atomics:put(Time, 1, 900000),
    fill(Digest, 1023),
    full = ssr_sessions_new(Digest),
    {ok, Digest, LaterKey} = ssr_sessions_get(Later),
    ok.

share(Digest) ->
    ok = ssr_sessions_start(),
    [ssr_sessions_new(Digest) || _ <- lists:seq(1, 1024)],
    Other = binary:encode_hex(crypto:hash(sha256, <<"other">>), lowercase),
    {ok, _, _} = ssr_sessions_new(Other),
    ok.

timeout(Digest) ->
    ok = ssr_sessions_start(),
    {ok, Id, _} = ssr_sessions_new(Digest),
    Store = whereis(aiv_ssr_sessions),
    true = erlang:suspend_process(Store),
    try
        [full, missing, ok] = race([
            fun() -> ssr_sessions_new(Digest) end,
            fun() -> ssr_sessions_get(Id) end,
            fun() -> ssr_sessions_drop(Id) end
        ]),
        %% The sensitive process hides pending requests from inspection.
        {messages, []} = process_info(Store, messages)
    after true = erlang:resume_process(Store) end,
    missing = ssr_sessions_get(Id),
    fill(Digest, 1024),
    full = ssr_sessions_new(Digest),
    ok.
"#;
