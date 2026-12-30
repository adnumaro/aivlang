#!/usr/bin/env escript
%% No sockets or database. Keep the actual authorization, vote boundary,
%% receipt, wire parser and frame codec in the tested command path.
-mode(compile).
-compile(nowarn_unused_function).
-define(AIV_GATED,true).
-include("../../../../packages/server/ledger.hrl").
-include("../../../../packages/http/listen.hrl").
-include("../../../../packages/server/identity.hrl").
-include("../../../../packages/server/access.hrl").
-include("../../../../packages/server/gate.hrl").
-include("../../../../packages/server/seal.hrl").

main([Path,"kept"]) -> kept(Path);
main(["receipts"]) -> receipts();
main([Path]) ->
    process_flag(sensitive,true),
    {ok,#file_info{uid=Uid}} = file:read_file_info(Path),
    Source = {Path,Uid},
    People = [<<"a">>,<<"b">>,<<"c">>,<<"d">>,<<"e">>],
    Tokens = maps:from_list([{token(P),P} || P <- People]),
    Keys = {keys(),keys()},
    Drafts = [draft(P,Keys) || P <- People],
    Rows = [group(Source,People,Tokens,Owner,Mask,Drafts,Keys)
            || Owner <- People, Mask <- lists:seq(0,31)],
    ok = file:write(standard_io,Rows).

%% The second write leaves the visible version unchanged. The third write
%% therefore starts at a different version from its physical predecessor.
receipts() ->
    process_flag(sensitive,true),
    Keys = {keys(),keys()},
    Owner = <<"a">>,
    Digest = token(Owner),
    Grant = #{<<"owner">>=>Owner,<<"members">>=>[],<<"editors">>=>[],
              <<"revision">>=>0,<<"approvals">>=>[]},
    Directory = {unused,#{Digest=>Owner},#{<<"doc">>=>Grant}},
    Send = fun(Input,Rows) ->
        Action = gate_record(iolist_to_binary(json:encode(Input))),
        Action(Directory,<<"example">>,Digest,{postgres,#{history=>Rows},Keys})
    end,
    Writes = [{<<"create">>,0,<<"A">>,1},{<<"same">>,1,<<"A">>,1},
              {<<"edit">>,1,<<"B">>,2},{<<"later">>,2,<<"C">>,3}],
    {Sent,History} = lists:mapfoldl(fun({Id,V,Title,Next},Rows) ->
        Input = #{<<"id">>=>Id,<<"key">>=><<"doc">>,<<"version">>=>V,
                  <<"value">>=>#{<<"status">>=><<"Draft">>,<<"title">>=>Title}},
        {Receipt,commit} = Send(Input,Rows),
        #{<<"id">>:=Id,<<"version">>:=Next,<<"commit">>:=true} = Receipt,
        {{Input,Receipt},Rows ++ [erase(inserted)]}
    end,[],Writes),
    %% Retry only after all four commits. Recover the exact receipt only for
    %% the original input, even if a newer receipt has the same version.
    [begin
        Expected = case V of Original -> {Receipt,replay}; _ -> changed end,
        Expected = try Send(Input#{<<"version">>:=V},History)
                   catch throw:aiv_changed -> changed end,
        undefined = erase(inserted)
    end || {#{<<"version">>:=Original}=Input,Receipt} <- Sent, V <- lists:seq(0,3)],
    ok = file:write(standard_io,<<"receipts">>).

%% The policy is asked for once each time that the file is read and decoded.
kept(Path) ->
    {ok,#file_info{uid=Uid}} = file:read_file_info(Path),
    Look = fun() ->
        put(reads,0),
        {_,_,#{<<"doc">>:=#{<<"owner">>:=Owner}}} = gate_directory({Path,Uid},<<"example">>),
        {Owner,erase(reads)}
    end,
    Write = fun(File,Owner) ->
        ok = file:write_file(File,json:encode(#{
            <<"namespace">>=><<"example">>,<<"policy">>=><<"sample">>,<<"tokens">>=>#{},
            <<"records">>=>#{<<"doc">>=>#{<<"owner">>=>Owner}}})),
        ok = file:change_mode(File,8#600)
    end,
    %% gate_directory caches a stamp when Changed < Now - 1, in whole seconds.
    %% Wait for that boundary on this file, allowing for timer resolution.
    Settle = fun() ->
        {ok,#file_info{ctime=Changed}} = file:read_file_info(Path,[{time,posix}]),
        Left = (Changed + 2) * 1000 - erlang:system_time(millisecond),
        timer:sleep(min(3000,max(0,Left + 10)))
    end,
    %% A file that has just changed is read each time.
    Write(Path,<<"a">>),
    [{<<"a">>,1},{<<"a">>,1}] = [Look(),Look()],
    Settle(),
    [{<<"a">>,1},{<<"a">>,0},{<<"a">>,0}] = [Look(),Look(),Look()],
    %% The same length in the same file, and then another file in its place.
    Write(Path,<<"b">>),
    [{<<"b">>,1},{<<"b">>,1}] = [Look(),Look()],
    Settle(),
    [{<<"b">>,1},{<<"b">>,0}] = [Look(),Look()],
    Write(Path ++ ".next",<<"c">>),
    ok = file:rename(Path ++ ".next",Path),
    [{<<"c">>,1},{<<"c">>,1}] = [Look(),Look()],
    Settle(),
    [{<<"c">>,1},{<<"c">>,0}] = [Look(),Look()],
    %% What was kept does not outlive the file or its protection.
    Refused = fun() -> refused = try Look() catch error:_ -> refused end end,
    ok = file:change_mode(Path,8#644),
    Refused(),
    ok = file:change_mode(Path,8#600),
    {<<"c">>,1} = Look(),
    ok = file:delete(Path),
    Refused(),
    ok = file:write(standard_io,<<"kept">>).

group({File,_}=Source,People,Tokens,Owner,Mask,Drafts,Keys) ->
    Voters = [P || {P,I} <- lists:zip(People,lists:seq(0,4)), Mask band (1 bsl I) =/= 0],
    Grant = #{<<"owner">>=>Owner,<<"members">>=>People,<<"editors">>=>lists:sublist(People,4),
              <<"revision">>=>1,<<"approvals">>=>Voters ++ Voters},
    Directory = #{<<"namespace">>=><<"example">>,<<"policy">>=><<"sample">>,
                  <<"tokens">>=>Tokens,<<"records">>=>#{<<"doc">>=>Grant}},
    ok = file:write_file(File,json:encode(Directory)),
    Snapshot = gate_directory(Source,<<"example">>),
    Scopes = [gate_actor(Snapshot,<<"example">>,token(P),<<"doc">>,{postgres,unused,Keys}) || P <- People],
    [begin
        %% Try the same receipt from a second genuinely authorized editor.
        Other = hd([S || {Id,editor,_}=S <- Scopes, Id =/= Actor]),
        [publish_case(Scope,Other,Draft,Keys) || Draft <- Drafts]
    end || {Actor,_,_}=Scope <- Scopes].

draft(Writer,Keys) ->
    Input = #{<<"id">>=><<"save">>,<<"key">>=><<"doc">>,<<"version">>=>0,
              <<"value">>=>#{<<"status">>=><<"Draft">>,<<"title">>=><<"sample">>}},
    {write,Input} = gate_parse(iolist_to_binary(json:encode(Input))),
    {Another,Seal} = Keys,
    Actor = gate_ref(Seal,<<"example">>,<<"doc">>,Writer),
    %% A service with the same names and other keys has other references.
    false = Actor =:= gate_ref(Another,<<"example">>,<<"doc">>,Writer),
    Stored = Input#{<<"actor">>=>Actor},
    Bytes = iolist_to_binary(json:encode(Stored)),
    invalid = try gate_parse(Bytes) catch error:{badmatch,Stored} -> invalid end,
    persist(Stored,{postgres,unused,Keys}),
    Stored = erase(inserted),
    Saved = {postgres,#{receipt=>Stored},Keys},
    replay = check(Stored,Saved),
    conflict = check(Stored#{<<"actor">>:=gate_ref(Seal,<<"example">>,<<"doc">>,<<"other">>)},Saved),
    Stored.

publish_case(Scope,Other,Draft,Keys) ->
    Live = {postgres,#{receipt=>none,draft=>Draft},Keys},
    case attempt(Scope,Live) of
        denied ->
            undefined = erase(inserted),
            <<"deny\n">>;
        {Receipt,commit} ->
            #{<<"actor">>:=Actor,<<"value">>:=Value} = Stored = erase(inserted),
            {Actor,editor,Grant} = Scope,
            #{<<"value">>:=Old} = Draft,
            Value = Old#{<<"status">>:=<<"Published">>},
            Expected = #{<<"commit">>=>true,<<"id">>=><<"publish">>,<<"key">>=><<"doc">>,<<"version">>=>2},
            Expected = Receipt,
            %% An otherwise valid publication cannot reuse a stale approval
            %% or apply its grant to a different draft revision.
            denied = attempt({Actor,editor,Grant#{<<"revision">>:=0}},Live),
            denied = attempt(Scope,Live,2),
            %% A lost response must be recoverable without the old approvals.
            %% Only the recovered frame is available. Another write is a failure.
            Restart = {postgres,#{receipt=>Stored},Keys},
            Changed = Grant#{<<"approvals">>:=[]},
            {Receipt,replay} = attempt({Actor,editor,Changed},Restart),
            denied = attempt({Actor,member,Grant},Restart),
            denied = attempt(Scope,Restart,2),
            denied = attempt(Other,Restart),
            undefined = erase(inserted),
            <<"commit\n">>
    end.

attempt(Scope,Live) -> attempt(Scope,Live,1).
attempt(Scope,Live,Revision) ->
    try gate_publish(Scope,<<"example">>,<<"doc">>,<<"publish">>,Revision,Live)
    catch
        %% As gate_transact answers a route in JSON.
        throw:Why when Why =:= aiv_denied; Why =:= aiv_sent; Why =:= aiv_changed -> denied
    end.

%% Each insert is opened, sealed and opened again with other keys. The process
%% dictionary is only a single-write spy.
pg_insert(_, {Old,New}, Command) ->
    {Command,Texts} = open_frame(Old,0,seal_frame(Old,0,Command)),
    {Reopened,Texts} = open_frame(New,0,seal_frame(New,0,Command,Texts)),
    Command = Reopened,
    undefined = put(inserted,Reopened).

pg_prior(#{history:=Rows},_,Id,Key) ->
    case [Row || #{<<"id">>:=I,<<"key">>:=K}=Row <- Rows, I =:= Id, K =:= Key] of
        [] -> none;
        [Receipt] -> Receipt
    end;
pg_prior(#{receipt:=Receipt},_,_,_) -> Receipt.
pg_current_command(#{history:=[]},_,_) -> none;
pg_current_command(#{history:=Rows},_,_) -> lists:last(Rows);
pg_current_command(#{draft:=Draft},_,_) -> Draft.
pg_revision_command(Key,V,{postgres,#{history:=Rows},_}) ->
    Command = lists:nth(V,Rows),
    {V,_} = pg_value(Key,Command),
    Command.
pg_value(_,none) -> {0,#{}};
pg_value(Key,#{<<"key">>:=Key,<<"version">>:=V,<<"value">>:=Value}) -> {V+1,Value}.

%% Vote yes only on the ordinary four-field envelope.
invoke(#{<<"intent">>:=Command,<<"state">>:=Previous}) ->
    4 = map_size(Command),
    false = maps:is_key(<<"actor">>,Command),
    false = maps:is_key(<<"actor">>,Previous),
    #{<<"commit">>=>true}.

gate_policy() ->
    case get(reads) of undefined -> ok; N -> put(reads,N+1) end,
    {<<"sample">>,<<"status">>,2,#{<<"status">>=>member,<<"title">>=>editor}}.
%% A version has a count for each reader, as in every service without lists inside a record.
gate_counting() -> true.
token(P) -> binary:encode_hex(crypto:hash(sha256,P),lowercase).
aiv_shape() -> <<"offline-access-v2">>.
keys() -> seal_keys(seal_scope([<<"example">>]),aiv_shape(),seal_new()).

field(K,V,Acc) -> false = maps:is_key(K,Acc), Acc#{K=>V}.
%% The local-directory profile must never consult the online issuer.
pg_transaction(_,_,_) -> error(unexpected_database_transaction).
pg_cached(_,_,_,_) -> error(unexpected_issuer_query).
pg_open(_) -> error(unexpected).
pg_authorize(_,_) -> error(unexpected).
pg_authorize(_,_,_) -> error(unexpected).
pg_row(_,_,_) -> error(unexpected).
pg_read(_,_,_) -> error(unexpected).
aiv_storage() -> error(unexpected).
