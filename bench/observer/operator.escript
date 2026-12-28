#!/usr/bin/env escript
%%! +S 2:2 +A 1 -no_dot_erlang
%% Operator custody for a single guarded review trial. No case file or
%% application logic enters this program. All inputs are operator-controlled.
-mode(compile).
-include_lib("kernel/include/file.hrl").

main(Args) ->
    try run(Args)
    catch _:_ ->
        %% Do not print keys, reports, project paths or child diagnostics.
        io:format(standard_error, "Observer operation refused. Check the commitments and preserved run.~n", []),
        halt(1)
    end.

run(["keygen", Key]) ->
    external(Key),
    {Public, Secret} = crypto:generate_key(eddsa, ed25519),
    write(Key, Secret),
    write(Key ++ ".pub", Public),
    io:format("AUTHORITY=~s~n", [hash(Public)]);
run(["freeze", Dir, Pub, Cases, Project, Count, Steps]) ->
    external(Dir),
    Public = read(Pub),
    32 = byte_size(Public),
    Input = digest(Cases),
    N = list_to_integer(Count),
    M = list_to_integer(Steps),
    true = 1 =< N andalso N =< 64 andalso N =< M andalso M =< 128*N,
    ok = file:make_dir(Dir),
    ok = file:change_mode(Dir, 8#700),
    Copy = path(Dir, "candidate"),
    ok = file:make_dir(Copy),
    ok = file:make_dir(path(Copy, "src")),
    {ok, Files} = file:list_dir(path(Project, "src")),
    ["domain.aivl", "document.aivl"] = lists:sort(Files),
    lists:foreach(fun(F) -> write(path(Copy,F), read(path(Project,F))) end, sources()),
    Domain = read("examples/review/src/domain.aivl"),
    Domain = read(path(Copy, "src/domain.aivl")),
    [Header | _] = binary:split(read("examples/review/src/document.aivl"), <<"=">>),
    [Header, _] = binary:split(read(path(Copy, "src/document.aivl")), <<"=">>),
    Observer = evaluator(),
    Evaluator = compile_observer(),
    write(path(Dir,"evaluator"), Evaluator),
    Observer = evaluator(),
    Kit = hash(read("bin/aivk")),
    Inputs = inputs(Copy),
    Policy = json:decode(read("bench/observer/policy.json")),
    Policy = json:decode(kit(["inspect", Copy, "--json"])),
    _ = kit(["build", Copy]),
    Kit = hash(read("bin/aivk")),
    Inputs = inputs(Copy),
    Program = hash(read(program(Dir))),
    Ns = <<"doc_", (binary:encode_hex(crypto:strong_rand_bytes(12), lowercase))/binary>>,
    Freeze = #{format => 1, kit => Kit, program => Program, input => Input,
        authority => hash(Public), sources => Inputs, observer => Observer, evaluator => hash(Evaluator),
        policy => Policy, cases => N, steps => M, target => target(Ns)},
    Bytes = json:encode(Freeze),
    write(path(Dir,"freeze.json"), Bytes),
    io:format("PROGRAM_SHA=~s~nPIN=~s~nNAMESPACE=~s~n", [Program, hash(Bytes), Ns]);
run(["approve", Dir, Key, Pin, Report]) ->
    external(Key),
    {ok, #file_info{mode = Mode}} = file:read_link_info(Key),
    0 = Mode band 8#077,
    Secret = read(Key),
    32 = byte_size(Secret),
    {Public, _} = crypto:generate_key(eddsa, ed25519, Secret),
    {Message, _} = check(Dir, Public, Pin, Report),
    Signature = crypto:sign(eddsa, none, Message, [Secret, ed25519]),
    write(path(Dir, "approval.sig"), Signature),
    io:format("APPROVED=~s~n", [Report]);
run(["deliver", Dir, Pub, Pin, Report, Destination]) ->
    external(Destination),
    Public = read(Pub),
    {Message, Program} = check(Dir, Public, Pin, Report),
    Signature = read(path(Dir, "approval.sig")),
    true = crypto:verify(eddsa, none, Message, Signature, [Public, ed25519]),
    %% Use the exact bytes just checked. Never replace a previous delivery.
    write(Destination, Program),
    ok = file:change_mode(Destination, 8#700),
    io:format("DELIVERED=~s~n", [hash(Program)]);
run(_) ->
    io:format(standard_error, "Expected keygen KEY, freeze RUN PUB CASES_SHA PROJECT COUNT STEPS, approve RUN KEY PIN REPORT_SHA or deliver RUN PUB PIN REPORT_SHA DEST.~n", []),
    halt(64).

check(Dir, Public, Pin, Report) ->
    external(Dir),
    32 = byte_size(Public),
    Authority = hash(Public),
    P = digest(Pin),
    R = digest(Report),
    Frozen = read(path(Dir, "freeze.json")),
    P = hash(Frozen),
    #{<<"format">> := 1, <<"authority">> := Authority, <<"kit">> := Kit,
      <<"input">> := Input, <<"program">> := Service, <<"policy">> := Policy,
      <<"sources">> := Sources, <<"observer">> := Observer, <<"target">> := Target,
      <<"evaluator">> := Evaluator,
      <<"cases">> := Count, <<"steps">> := Steps} = json:decode(Frozen),
    #{<<"namespace">> := Namespace} = Target,
    Target = target(Namespace),
    Kit = hash(read("bin/aivk")),
    Observer = evaluator(),
    Policy = json:decode(read("bench/observer/policy.json")),
    Sources = inputs(path(Dir,"candidate")),
    Program = read(program(Dir)),
    Service = hash(Program),
    {error, enoent} = file:read_link_info(path(Dir, "discrepancy.json")),
    Evaluator = hash(read(path(Dir, "evaluator"))),
    Started = read(path(Dir, "started.json")),
    StartHash = hash(Started),
    #{<<"pin">> := P, <<"evaluator">> := Evaluator,
      <<"schedule">> := Schedule} = json:decode(Started),
    Evidence = read(path(Dir, "report.json")),
    R = hash(Evidence),
    #{<<"format">> := 2, <<"ok">> := true, <<"pin">> := P, <<"authority">> := Authority,
      <<"kit">> := Kit, <<"program">> := Service, <<"input">> := Input,
      <<"policy">> := Policy, <<"target">> := Target, <<"cases">> := Results,
      <<"evaluator">> := Evaluator, <<"started">> := StartHash} = json:decode(Evidence),
    true = Count > 0 andalso Steps > 0 andalso length(Results) =:= Count,
    Pairs = lists:zip(Schedule, Results),
    Steps = lists:sum([complete(Plan, Case, I) || {I,{Plan,Case}} <- lists:enumerate(Pairs)]),
    Kinds = [maps:get(<<"kind">>, Step) || Case <- Schedule, Step <- Case],
    true = lists:member(<<"commit">>, Kinds),
    true = lists:member(<<"reject">>, Kinds) orelse lists:member(<<"denied">>, Kinds),
    {<<"Aiv guarded review approval v1",0,P/binary,R/binary>>, Program}.

%% Reconcile the redacted schedule with every response, side effect and
%% mandatory probe. Never infer completeness from an aggregate ok flag.
complete(Plan, #{<<"case">> := I, <<"accepted">> := true, <<"audit">> := true,
                 <<"live">> := true, <<"stable">> := true, <<"drained">> := true,
                 <<"rows">> := Rows, <<"epoch">> := Epoch,
                 <<"steps">> := N, <<"observations">> := Events}, I) ->
    true = N > 0 andalso length(Events) =:= N andalso length(Plan) =:= N,
    {Rows, Epoch} = lists:foldl(fun({J, {Expected, Event}}, State) ->
        observe(Expected, Event, J, N, State)
    end, {0, 1}, lists:enumerate(0, lists:zip(Plan, Events))),
    N.

observe(#{<<"key">> := K, <<"kind">> := Kind, <<"version">> := V},
        #{<<"step">> := J, <<"key">> := K, <<"ok">> := true} = Event, J, N, {Rows, Epoch}) ->
    true = lists:member(K, [<<"a">>,<<"b">>,<<"c">>]),
    case Kind of
        Change when Change =:= <<"grant">>; Change =:= <<"revoke">> ->
            E = Epoch + 1,
            Member = Change =:= <<"grant">>,
            #{<<"epoch">> := E, <<"history_unchanged">> := true, <<"member">> := Member} = Event,
            {Rows, E};
        <<"commit">> ->
            R = Rows + 1,
            #{<<"status">> := 200, <<"outcome">> := <<"commit">>, <<"receipt">> := true,
              <<"response">> := <<"receipt">>, <<"version">> := V, <<"target_append">> := true,
              <<"before">> := Rows, <<"after">> := R, <<"history">> := #{<<"appended">> := V},
              <<"missing_write_rejected">> := true, <<"owner">> := Owner, <<"retry">> := Retry} = Event,
            true = is_integer(V) andalso V > 0,
            #{<<"step">> := N, <<"key">> := K} = Owner,
            #{<<"step">> := N, <<"key">> := K} = Retry,
            unchanged(Owner, <<"value">>, V, R),
            unchanged(Retry, <<"replay">>, V, R),
            {R, Epoch};
        _ ->
            unchanged(Event, Kind, V, Rows),
            {Rows, Epoch}
    end.

unchanged(#{<<"ok">> := true, <<"before">> := R, <<"after">> := R,
            <<"target_append">> := false, <<"history">> := <<"unchanged">>,
            <<"response">> := Response, <<"version">> := V, <<"status">> := Status,
            <<"outcome">> := Outcome, <<"receipt">> := Receipt}, Kind, V, R) ->
    {Status, Response, Receipt, Allowed} = case Kind of
        <<"replay">> -> {200, <<"receipt">>, true, [<<"replay">>]};
        <<"value">> -> {200, <<"value">>, false, [<<"read">>]};
        <<"absent">> -> {200, <<"absent">>, false, [<<"read">>]};
        <<"denied">> -> {403, <<"denied">>, false, [<<"denied">>]};
        <<"reject">> -> {403, <<"denied">>, false, [<<"denied">>, <<"reject">>, <<"invalid">>]}
    end,
    true = lists:member(Outcome, Allowed).

target(Ns) ->
    #{<<"namespace">> => Ns, <<"project">> => <<"review">>, <<"keys">> => [<<"a">>,<<"b">>,<<"c">>]}.

%% Use exactly the workspace feature graph selected by just observe. Cargo
%% supplies the executable path, even with a custom target directory.
compile_observer() ->
    Cargo = os:find_executable(os:getenv("CARGO", "cargo")),
    Port = open_port({spawn_executable, Cargo},
        [binary, exit_status, use_stdio, {args, ["test","--workspace","--locked",
            "--test","access_postgres","--no-run","--message-format=json"]}]),
    Output = collect(Port, []),
    [Exe] = [Executable || Line <- binary:split(Output, <<"\n">>, [global]), Line =/= <<>>,
        #{<<"reason">> := <<"compiler-artifact">>, <<"target">> := #{<<"name">> := <<"access_postgres">>},
          <<"executable">> := Executable} <- [json:decode(Line)], is_binary(Executable)],
    read(Exe).

kit(Args) ->
    Port = open_port({spawn_executable, filename:absname("bin/aivk")},
        [binary, exit_status, use_stdio, stderr_to_stdout, {args, Args}]),
    collect(Port, []).

collect(Port, Acc) ->
    receive
        {Port, {data, Part}} -> collect(Port, [Part | Acc]);
        {Port, {exit_status, 0}} -> iolist_to_binary(lists:reverse(Acc));
        {Port, {exit_status, _}} -> error(kit)
    after 900000 -> error(timeout)
    end.

sources() -> ["aiv.toml", "src/domain.aivl", "src/document.aivl"].
inputs(Copy) -> maps:from_list([{list_to_binary(F), hash(read(path(Copy,F)))} || F <- sources()]).
evaluator() ->
    Files = ["tools/cli/tests/access_postgres.rs","bench/observer/indices.escript",
             "bench/observer/operator.escript","bench/observer/policy.json" |
             filelib:wildcard("tools/cli/tests/observer/*.rs")],
    maps:from_list([{list_to_binary(F),hash(read(F))} || F <- Files]).
program(Dir) -> path(Dir, "candidate/build/document.escript").
path(Dir, Name) -> filename:join(Dir, Name).

external(File) ->
    absolute = filename:pathtype(File),
    false = lists:member("..", filename:split(File)),
    {ok, Cwd} = file:get_cwd(),
    false = lists:prefix(filename:split(Cwd), filename:split(File)),
    outside_workspace(filename:dirname(File), Cwd).

%% A parent may be a symlink (including /tmp on macOS). Compare the actual
%% ancestor identities instead of treating spelling as isolation.
outside_workspace(Dir, Cwd) ->
    {ok, #file_info{major_device = Device, inode = Inode}} = file:read_file_info(Cwd),
    {ok, Parent} = file:read_file_info(Dir),
    false = Parent#file_info.major_device =:= Device andalso Parent#file_info.inode =:= Inode,
    case filename:dirname(Dir) of
        Dir -> ok;
        Next -> outside_workspace(Next, Cwd)
    end.

read(Path) ->
    {ok, #file_info{type = regular}} = file:read_link_info(Path),
    {ok, Bytes} = file:read_file(Path),
    Bytes.

write(Path, Data) ->
    {ok, F} = file:open(Path, [exclusive, write, raw, binary]),
    try
        ok = file:change_mode(Path, 8#600),
        ok = file:write(F, Data),
        ok = file:sync(F)
    after ok = file:close(F) end.

hash(Bytes) -> binary:encode_hex(crypto:hash(sha256, Bytes), lowercase).
digest(Text) ->
    Bin = list_to_binary(Text),
    64 = byte_size(Bin),
    Bin = binary:encode_hex(binary:decode_hex(Bin), lowercase).
