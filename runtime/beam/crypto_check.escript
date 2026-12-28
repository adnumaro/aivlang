#!/usr/bin/env escript
%% The Kit appends the storage codec. This probe cannot invoke a voter or
%% access a namespace. Only the checked algorithm name crosses the boundary.
-mode(compile).
-define(MAX_FRAME, 1048576).

aiv_shape() -> <<"probe">>.
parse(Bytes) -> {write, json:decode(Bytes)}.

main([Cipher]) ->
    process_flag(sensitive, true),
    ok = logger:set_primary_config(level, none),
    try
        Env = "AIV_PROBE_RANDOM",
        true = os:putenv(Env, binary_to_list(binary:encode_hex(crypto:strong_rand_bytes(32)))),
        Policy = {list_to_binary(Cipher), <<"probe">>, Env, undefined},
        Seal = seal_keys(<<"probe-one">>, Policy),
        Other = seal_keys(<<"probe-two">>, Policy),
        true = os:unsetenv(Env),
        Command = #{<<"id">> => <<"request">>, <<"key">> => <<"entity">>,
                    <<"version">> => 0, <<"value">> => #{}},
        Bytes = iolist_to_binary(json:encode(Command)),
        [I,K,V,Frame] = Saved = seal_frame(Seal, 0, Command, Bytes),
        <<_:12/binary,_:16/binary,Body/binary>> = Frame,
        true = byte_size(Body) =:= byte_size(Bytes),
        {Command,Bytes} = open_frame(Seal, 0, Saved),
        <<Nonce:12/binary,First,Tail/binary>> = Frame,
        ok = reject(Seal, [I,K,V,<<Nonce/binary,(First bxor 1),Tail/binary>>]),
        ok = reject(Seal, [I,K,V+1,Frame]),
        ok = reject(Other, Saved),
        Providers = [Lib || {_,_,Lib} <- crypto:info_lib()],
        true = Providers =/= [],
        Known = crypto:supports(public_keys),
        io:put_chars([json:encode(#{otp => list_to_binary(erlang:system_info(otp_release)),
              providers => Providers, cipher => list_to_binary(Cipher),
              %% Whether this OTP can check an approval, which has a signature of each.
              signatures => #{'Ed25519' => lists:member(eddsa, Known),
                              'SLH-DSA-SHA2-128s' => lists:member(slh_dsa_sha2_128s, Known)},
              round_trip => true, rejected => [changed_tag,changed_revision,wrong_scope]}), $\n])
    catch _:_ -> halt(74) end.

reject(Seal, Saved) ->
    try open_frame(Seal, 0, Saved) of
        _ -> unexpected
    catch error:{badmatch,false} -> ok end.
