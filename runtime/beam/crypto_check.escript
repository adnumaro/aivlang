#!/usr/bin/env escript
%% The Kit appends how the service seals (packages/server/seal.hrl). This probe cannot invoke a
%% voter or access a namespace, and its keys are random and die with it.
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).

aiv_shape() -> <<"probe">>.
stored(_) -> ok.

main([]) ->
    process_flag(sensitive, true),
    ok = logger:set_primary_config(level, none),
    try
        ok = seal_known(),
        [Seal, Other] = [probe(Scope) || Scope <- [<<"one">>, <<"two">>]],
        Command = #{<<"id">> => <<"request">>, <<"key">> => <<"entity">>,
                    <<"version">> => 0, <<"value">> => #{}},
        [I,K,V,Frame] = Saved = seal_frame(Seal, 0, Command),
        {Command,_} = open_frame(Seal, 0, Saved),
        Size = byte_size(Frame) - 1,
        <<Start:Size/binary,Last>> = Frame,
        ok = reject(Seal, [I,K,V,<<Start/binary,(Last bxor 1)>>]),
        ok = reject(Seal, [I,K,V+1,Frame]),
        ok = reject(Seal#{scope := <<"two">>}, Saved),
        ok = reject(Other, Saved),
        Providers = [Lib || {_,_,Lib} <- crypto:info_lib()],
        true = Providers =/= [],
        Known = crypto:supports(public_keys),
        io:put_chars([json:encode(#{otp => list_to_binary(erlang:system_info(otp_release)),
              providers => Providers, cipher => <<"xaes-256-gcm">>, known_answers => true,
              %% Whether this OTP can check an approval, which has a signature of each.
              signatures => #{'Ed25519' => lists:member(eddsa, Known),
                              'SLH-DSA-SHA2-128s' => lists:member(slh_dsa_sha2_128s, Known)},
              round_trip => true, rejected => [changed_tag,changed_revision,wrong_scope,wrong_key]}), $\n])
    catch _:_ -> halt(74) end.

probe(Scope) ->
    [Key, Index] = [crypto:strong_rand_bytes(32) || _ <- [1,2]],
    #{scope => Scope, number => 1, seals => #{1 => seal_key(Key)}, index => Index}.

reject(Seal, Saved) ->
    try open_frame(Seal, 0, Saved) of
        _ -> unexpected
    catch error:_ -> ok end.
