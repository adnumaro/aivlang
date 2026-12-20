#!/usr/bin/env escript
%%! +S 2:2 +A 1 -no_dot_erlang
%% Verify the signed record for the archived trial from this checkout.
%% This never executes a downloaded service or loads code from the archive.
-mode(compile).
main([Dir]) ->
    try verify(Dir)
    catch _:_ -> io:format(standard_error, "Unverified observation.~n", []), halt(1)
    end;
main(_) -> io:format(standard_error, "Expected the extracted evidence directory.~n", []), halt(64).

verify(Dir) ->
    Load = fun(Name) -> read(filename:join(Dir, Name)) end,
    Key = Load("authority.pub"),
    Authority = <<"87cf9e7a4ee569cea27864b6fbf7d90c74f125fb3144e35277a3b88f2493bf95">>,
    Authority = hash(Key),
    Freeze = Load("freeze.json"),
    Report = Load("report.json"),
    Pin = hash(Freeze),
    Digest = hash(Report),
    Message = <<"Aiv guarded review approval v1",0,Pin/binary,Digest/binary>>,
    true = crypto:verify(eddsa, none, Message, Load("approval.sig"), [Key, ed25519]),
    Cases = <<"43b95e581a0709acc042672fd22a9d64d0abdf2c0eced6147dd82d5e7f89aa98">>,
    Cases = hash(Load("cases.jsonl")),
    Start = hash(Load("started.json")),
    Vote = hash(read("bench/acceptance-020/submission.aivl")),
    Domain = hash(read("examples/review/src/domain.aivl")),
    Manifest = hash(read("examples/review/aiv.toml")),
    Policy = json:decode(read("bench/observer/policy.json")),
    #{<<"format">> := 1, <<"cases">> := 6, <<"steps">> := 28,
      <<"authority">> := Authority, <<"input">> := Cases, <<"policy">> := Policy,
      <<"sources">> := #{<<"aiv.toml">> := Manifest, <<"src/domain.aivl">> := Domain,
                         <<"src/review.aivl">> := Vote},
      <<"evaluator">> := Evaluator, <<"kit">> := Kit,
      <<"target">> := Target, <<"program">> := Program} = json:decode(Freeze),
    #{<<"format">> := 2, <<"ok">> := true, <<"pin">> := Pin, <<"input">> := Cases,
      <<"authority">> := Authority, <<"policy">> := Policy, <<"started">> := Start,
      <<"evaluator">> := Evaluator, <<"kit">> := Kit, <<"target">> := Target,
      <<"program">> := Program, <<"cases">> := Results} = json:decode(Report),
    6 = length(Results),
    28 = lists:sum([begin
        #{<<"accepted">> := true, <<"audit">> := true, <<"stable">> := true,
          <<"drained">> := true, <<"live">> := true, <<"observations">> := Events,
          <<"steps">> := N} = Result,
        N = length(Events)
    end || Result <- Results]),
    io:format("Signed review observation verified. 6 cases, 28 steps.~nProgram ~s~nReport ~s~n",
              [Program, Digest]).

read(Path) -> {ok, Bytes} = file:read_file(Path), Bytes.
hash(Bytes) -> binary:encode_hex(crypto:hash(sha256, Bytes), lowercase).
