#!/usr/bin/env escript
%%! +S 1:1 +A 1
-mode(compile).
-define(MAX_FRAME, 1048576).
-include("../../packages/server/seal.hrl").

%% Like frame.escript, decode the complete JSON and compare both the command
%% and its exact bytes. Excludes ingress validation, SQL, network and key setup.
aiv_shape() -> <<"raw">>.
parse(Bytes) ->
    try json:decode(Bytes) of
        #{<<"value">> := V} = Command when is_map(V) -> {write, Command};
        _ -> invalid
    catch error:_ -> invalid end.

%% OTP 28+ puts the tag last. Both conversions to/from the existing stored
%% nonce || tag || ciphertext layout are charged to the prepared arm.
prepare(#{algorithm := Cipher, data := Key} = Seal) ->
    (maps:remove(data, Seal))#{
        enc => crypto:crypto_one_time_aead_init(Cipher, Key, 16, true),
        dec => crypto:crypto_one_time_aead_init(Cipher, Key, 16, false)
    }.

prepared_seal(#{enc := Enc} = Seal, Position, Command, Bytes) ->
    [Request, Entity, Revision] = seal_metadata(Seal, Command),
    AAD = seal_aad(Seal, Position, Request, Entity, Revision),
    Nonce = crypto:strong_rand_bytes(12),
    Size = byte_size(Bytes),
    <<Body:Size/binary, Tag:16/binary>> = crypto:crypto_one_time_aead(Enc, Nonce, Bytes, AAD),
    [Request, Entity, Revision, <<Nonce/binary, Tag/binary, Body/binary>>].

prepared_open(#{dec := Dec} = Seal, Position,
              [Request, Entity, Revision, <<Nonce:12/binary, Tag:16/binary, Body/binary>>])
        when byte_size(Body) > 0, byte_size(Body) =< ?MAX_FRAME ->
    AAD = seal_aad(Seal, Position, Request, Entity, Revision),
    Bytes = crypto:crypto_one_time_aead(Dec, Nonce, [Body, Tag], AAD),
    true = is_binary(Bytes),
    {write, Command} = ?PARSE_STORED(Bytes),
    [Request, Entity, Revision] = seal_metadata(Seal, Command),
    {Command, Bytes}.

main([]) ->
    process_flag(sensitive, true),
    true = os:putenv("ERL_CRASH_DUMP_SECONDS", "0"),
    try
        Policies = policies(),
        Cases = [{128, 5000}, {1024, 5000}, {65536, 256}, {524288, 32}],
        Results = [sample(N, Repeat, Policy) || {N, Repeat} <- Cases, Policy <- Policies],
        Report = #{
            otp => list_to_binary(erlang:system_info(otp_release)),
            erts => list_to_binary(erlang:system_info(version)),
            arch => list_to_binary(erlang:system_info(system_architecture)),
            crypto => [Lib || {_, _, Lib} <- crypto:info_lib()],
            schedulers => erlang:system_info(schedulers_online),
            unit => <<"mean nanoseconds per operation in each round">>,
            warmup_iterations => 8,
            series => Results
        },
        io:put_chars([json:encode(Report), $\n])
    catch _:_ ->
        %% An exception trace may contain arguments with disposable keys.
        io:format(standard_error, "Prepared frame benchmark failed. Check OTP 28+, ciphers and frame checks.~n", []),
        halt(1)
    end.

policies() ->
    Env = "AIV_DISPOSABLE_BENCH_KEY",
    true = os:putenv(Env, binary_to_list(binary:encode_hex(crypto:strong_rand_bytes(32)))),
    try
        [seal_keys(<<"postgresbench">>, {Cipher, <<"v1">>, Env, undefined})
         || Cipher <- [<<"aes-256-gcm">>, <<"chacha20-poly1305">>]]
    after true = os:unsetenv(Env) end.

payload(Pad) ->
    iolist_to_binary(json:encode(#{id => <<"a">>, key => <<"k">>, version => 0,
                                   value => #{pad => binary:copy(<<"x">>, Pad)}})).

sample(Size, Repeat, #{cipher := Cipher} = Current) ->
    Bytes = payload(Size - byte_size(payload(0))),
    Size = byte_size(Bytes),
    {write, Command} = parse(Bytes),
    Prepared = prepare(Current),
    Seal = fun() -> seal_frame(Current, 0, Command, Bytes) end,
    NewSeal = fun() -> prepared_seal(Prepared, 0, Command, Bytes) end,
    Open = fun(Pos, F) -> open_frame(Current, Pos, F) end,
    NewOpen = fun(Pos, F) -> prepared_open(Prepared, Pos, F) end,
    Frame = Seal(),
    Other = NewSeal(),
    Rejections = verify(Current, [Open, NewOpen], Frame, Other, Command, Bytes),
    %% Both readers get the same stored frame. Every timed seal obtains its
    %% own fresh nonce. Keep the two kinds of work in separate timing loops.
    A = {current, seal, Seal},
    B = {prepared, seal, NewSeal},
    C = {current, open, fun() -> {Command, Bytes} = Open(0, Frame) end},
    D = {prepared, open, fun() -> {Command, Bytes} = NewOpen(0, Frame) end},
    %% Each arm occupies each position once and follows every other arm once.
    Orders = [[A,B,D,C], [B,C,A,D], [C,D,B,A], [D,A,C,B]],
    Rounds = [[measure(Arm, Repeat) || Arm <- Order] || Order <- Orders ++ lists:reverse(Orders)],
    #{cipher => Cipher, frame_bytes => Size, iterations => Repeat,
      cross_read => true, rejected => Rejections, rounds => Rounds,
      seal => summary(seal, Rounds), open => summary(open, Rounds)}.

verify(Current, Readers, Frame, Other, Command, Bytes) ->
    [I,K,V,Stored] = Frame,
    Size = byte_size(Bytes),
    <<N:12/binary,T:16/binary,B:Size/binary>> = Stored,
    [I,K,V,<<_:12/binary,_:16/binary,_:Size/binary>>] = Other,
    TooLarge = binary:copy(<<0>>, ?MAX_FRAME + 1),
    %% The last two inputs authenticate correctly. Opening must still reject
    %% invalid JSON and a mismatch between the decoded and indexed revision.
    Invalid = [
        {shape, 0, [I,K,V,N]},
        {shape, 0, [I,K,V,<<N/binary,T/binary>>]},
        {shape, 0, [I,K,V,<<N/binary,T/binary,TooLarge/binary>>]},
        {auth, 0, [I,K,V,<<(changed(N))/binary,T/binary,B/binary>>]},
        {auth, 0, [I,K,V,<<N/binary,(changed(T))/binary,B/binary>>]},
        {auth, 0, [I,K,V,<<N/binary,T/binary,(changed(B))/binary>>]},
        {auth, 0, [changed(I),K,V,Stored]},
        {auth, 0, [I,changed(K),V,Stored]},
        {auth, 0, [I,K,V+1,Stored]},
        {auth, 1, Frame},
        {json, 0, seal_frame(Current, 0, Command, <<"{">>)},
        {metadata, 0, seal_frame(Current, 0, Command#{<<"version">> := 1}, Bytes)}
    ],
    lists:foreach(fun(Read) ->
        {Command, Bytes} = Read(0, Frame),
        {Command, Bytes} = Read(0, Other),
        lists:foreach(fun({Why, Pos, Bad}) -> Why = rejection(Read, Pos, Bad) end, Invalid),
        {Command, Bytes} = Read(0, Frame)
    end, Readers),
    length(Readers) * length(Invalid).

rejection(Read, Pos, Bad) ->
    try Read(Pos, Bad) of
        _ -> accepted
    catch
        error:function_clause -> shape;
        error:{badmatch, false} -> auth;
        error:{badmatch, invalid} -> json;
        error:{badmatch, [_,_,_]} -> metadata
    end.

changed(<<First, Rest/binary>>) -> <<(First bxor 1), Rest/binary>>.

measure({Arm, Operation, Run}, Repeat) ->
    loop(8, Run),
    erlang:garbage_collect(),
    Start = erlang:monotonic_time(nanosecond),
    loop(Repeat, Run),
    Elapsed = erlang:monotonic_time(nanosecond) - Start,
    #{arm => Arm, operation => Operation, ns => round(Elapsed / Repeat)}.

loop(0, _) -> ok;
loop(N, Run) -> Run(), loop(N - 1, Run).

summary(Op, Rounds) ->
    Ns = fun(Arm) ->
        [T || Round <- Rounds, #{arm := A, operation := O, ns := T} <- Round,
              A =:= Arm, O =:= Op]
    end,
    Current = Ns(current),
    Prepared = Ns(prepared),
    Changes = [100 * (B / A - 1) || {A, B} <- lists:zip(Current, Prepared)],
    #{current_median_ns => median(Current), prepared_median_ns => median(Prepared),
      paired_median_change_pct => round(10 * median(Changes)) / 10}.

median(Samples) ->
    Mid = length(Samples) div 2,
    Sorted = lists:sort(Samples),
    (lists:nth(Mid, Sorted) + lists:nth(Mid + 1, Sorted)) / 2.
