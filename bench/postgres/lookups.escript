#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).
-define(MAX_FRAME, 1048576).
-include("../../runtime/seal.hrl").

%% Each simulated request computes its own indexes. The read arm opens an
%% authentic frame. A new write has no prior frame. No SQL or wire traffic.
aiv_shape() -> <<"raw">>.
parse(Bytes) -> {write, json:decode(Bytes)}.

main(Args) ->
    process_flag(sensitive, true),
    true = os:putenv("ERL_CRASH_DUMP_SECONDS", "0"),
    try
        Env = "AIV_LOOKUP_TRIAL",
        true = os:putenv(Env, binary_to_list(binary:encode_hex(crypto:strong_rand_bytes(32)))),
        Samples = [sample(Cipher, Env, Args) || Cipher <- [<<"aes-256-gcm">>, <<"chacha20-poly1305">>]],
        true = os:unsetenv(Env),
        io:put_chars([json:encode(#{otp => list_to_binary(erlang:system_info(otp_release)),
              unit => <<"nanoseconds per operation">>, series => Samples}), $\n])
    catch _:_ ->
        io:format(standard_error, "Lookup trial failed.~n", []), halt(1)
    end.

sample(Cipher, Env, Args) ->
    Policy = {Cipher, <<"v1">>, Env, unused},
    Base = seal_keys(<<"postgresbench">>, Policy),
    Other = seal_keys(<<"postgresother">>, Policy),
    Id = <<"sample">>, Key = <<"record">>,
    Cmd = #{<<"id">>=>Id, <<"key">>=>Key, <<"version">>=>0,
            <<"value">>=>#{<<"amount">>=>1}},
    Bytes = iolist_to_binary(json:encode(Cmd)),
    [I,K,V] = seal_metadata(Base, Cmd),
    Write = seal_write(Base, Id, Key),
    Read = seal_read(Base, Key),
    [I,K,V] = seal_metadata(Write, Cmd),
    [I,K,V] = seal_metadata(Read, Cmd),
    %% A different request, entity, purpose or scope cannot reuse the result.
    true = I =/= seal_index(Write, <<"entity">>, Id),
    true = K =/= seal_index(Write, <<"request">>, Key),
    Swapped = Cmd#{<<"id">>:=Key, <<"key">>:=Id},
    Previous = Cmd#{<<"id">>:= <<"old">>},
    lists:foreach(fun(Command) ->
        Expected = seal_metadata(Base,Command),
        Expected = seal_metadata(Write,Command),
        Expected = seal_metadata(Read,Command),
        Frame = seal_frame(Base,0,Command,iolist_to_binary(json:encode(Command))),
        {Command,_} = open_frame(Write,0,Frame)
    end, [Swapped, Previous]),
    Changed = maps:merge(Write,Other),
    ExpectedOther = seal_metadata(Other,Cmd),
    ExpectedOther = seal_metadata(Changed,Cmd),
    true = [I,K,V] =/= ExpectedOther,
    [I,K,V,Body] = Saved = seal_frame(Write,0,Cmd,Bytes),
    {Cmd,Bytes} = open_frame(Base,0,Saved),
    {Cmd,Bytes} = open_frame(Read,0,Saved),
    %% A supplied index cannot replace the authenticated one.
    ok = reject(Read,[K,I,V,Body]),
    ok = reject(Write,[I,K,V+1,Body]),
    ok = reject(Changed,Saved),
    {Cmd,Bytes} = open_frame(Write,0,Saved),
    RunWrite = fun(Seal) ->
        I = seal_index(Seal, <<"request">>, Id),
        K = seal_index(Seal, <<"entity">>, Key),
        K = seal_index(Seal, <<"entity">>, Key),
        [I,K,V,_] = seal_frame(Seal,0,Cmd,Bytes)
    end,
    RunRead = fun(Seal) ->
        K = seal_index(Seal, <<"entity">>, Key),
        {Cmd,Bytes} = open_frame(Seal,0,Saved)
    end,
    A = {write, direct, fun() -> RunWrite(Base) end},
    B = {write, reuse, fun() -> RunWrite(seal_write(Base,Id,Key)) end},
    C = {read, direct, fun() -> RunRead(Base) end},
    D = {read, reuse, fun() -> RunRead(seal_read(Base,Key)) end},
    N = case Args of [] -> 10000; ["--check"] -> 1 end,
    Orders = [[A,B,D,C],[B,C,A,D],[C,D,B,A],[D,A,C,B]],
    Rounds = [[measure(Arm,N) || Arm <- Order] || Order <- Orders ++ lists:reverse(Orders)],
    #{cipher=>Cipher, iterations=>N, bytes=>byte_size(Bytes), checked=>true, rounds=>Rounds}.

reject(Seal,Frame) ->
    try open_frame(Seal,0,Frame) of
        _ -> unexpected
    catch error:{badmatch,false} -> ok end.

measure({Kind,Arm,Run},N) ->
    repeat(8,Run),
    erlang:garbage_collect(),
    Start = erlang:monotonic_time(nanosecond),
    repeat(N,Run),
    #{operation=>Kind, arm=>Arm, ns=>round((erlang:monotonic_time(nanosecond)-Start)/N)}.

repeat(0,_) -> ok;
repeat(N,Run) -> Run(), repeat(N-1,Run).
