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
-include("../../../../packages/server/seal.hrl").

%% This host has no database, so no request of a namespace with its people in rows.
people_timed(Db) -> Db.

main([Path,"kept"]) -> kept(Path);
main([Path]) ->
    process_flag(sensitive,true),
    {ok,#file_info{uid=Uid}} = file:read_file_info(Path),
    Source = {Path,Uid},
    People = [<<"a">>,<<"b">>,<<"c">>,<<"d">>,<<"e">>],
    Tokens = maps:from_list([{token(P),P} || P <- People]),
    Keys = {key(<<"aes-256-gcm">>),key(<<"chacha20-poly1305">>)},
    Drafts = [draft(P,Keys) || P <- People],
    Rows = [group(Source,People,Tokens,Owner,Mask,Drafts,Keys)
            || Owner <- People, Mask <- lists:seq(0,31)],
    ok = file:write(standard_io,Rows).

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
    Settle = fun() -> timer:sleep(3000) end,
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
    Scopes = [gate_actor(Snapshot,<<"example">>,token(P),<<"doc">>) || P <- People],
    [begin
        %% Try the same receipt from a second genuinely authorized editor.
        Other = hd([S || {Id,editor,_}=S <- Scopes, Id =/= Actor]),
        [publish_case(Scope,Other,Draft,Keys) || Draft <- Drafts]
    end || {Actor,_,_}=Scope <- Scopes].

draft(Writer,Keys) ->
    Input = #{<<"id">>=><<"save">>,<<"key">>=><<"doc">>,<<"version">>=>0,
              <<"value">>=>#{<<"status">>=><<"Draft">>,<<"title">>=><<"sample">>}},
    {write,Input} = gate_parse(iolist_to_binary(json:encode(Input))),
    Stored = Input#{<<"actor">>=>gate_ref(<<"example">>,<<"doc">>,Writer)},
    Bytes = iolist_to_binary(json:encode(Stored)),
    invalid = try gate_parse(Bytes) catch error:{badmatch,Stored} -> invalid end,
    gate_persist(Stored,{postgres,unused,Keys}),
    Stored = erase(inserted),
    Saved = {postgres,#{receipt=>Stored},Keys},
    replay = check(Stored,Saved),
    conflict = check(Stored#{<<"actor">>:=gate_ref(<<"example">>,<<"doc">>,<<"other">>)},Saved),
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

%% Each insert is opened, resealed and opened again with a different key
%% and algorithm. The process dictionary is only a single-write spy.
pg_insert(_, {Old,New}, Command, Bytes) ->
    {Command,Bytes} = open_frame(Old,0,seal_frame(Old,0,Command,Bytes)),
    {Reopened,Bytes} = open_frame(New,0,seal_frame(New,0,Command,Bytes)),
    Command = Reopened,
    undefined = put(inserted,Reopened).

pg_prior(#{receipt:=Receipt},_,_,_) -> Receipt.
pg_current_command(#{draft:=Draft},_,_) -> Draft.
pg_value(Key,#{<<"key">>:=Key,<<"version">>:=V,<<"value">>:=Value}) -> {V+1,Value}.

%% Vote yes only on the ordinary four-field envelope.
invoke(#{<<"intent">>:=Command,<<"state">>:=Previous}) ->
    4 = map_size(Command),
    false = maps:is_key(<<"actor">>,Command),
    false = maps:is_key(<<"actor">>,Previous),
    #{<<"commit">>=>true}.

gate_policy() ->
    case get(reads) of undefined -> ok; N -> put(reads,N+1) end,
    {<<"sample">>,<<"status">>,2,#{}}.
token(P) -> binary:encode_hex(crypto:hash(sha256,P),lowercase).
aiv_shape() -> <<"offline-access-v2">>.
key(Cipher) ->
    Env = "AIV_OFFLINE_DISPOSABLE",
    true = os:putenv(Env,binary_to_list(binary:encode_hex(crypto:strong_rand_bytes(32)))),
    try seal_keys(<<"example">>,{Cipher,<<"sample">>,Env,unused})
    after true = os:unsetenv(Env) end.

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
