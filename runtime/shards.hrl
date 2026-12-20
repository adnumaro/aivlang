%% Only independent document services can opt in, at deployment. Sorted
%% names are stable across hosts, endpoint and key rotations. The roster,
%% algorithm version and local identity are bound into every shard's seal.
shard_names(Names) ->
    true = map_size(web_documents()) > 0,
    true = length(Names) >= 2 andalso length(Names) =< 16,
    Names = lists:usort(Names),
    Names = [pg_namespace(Name) || Name <- Names],
    binary:join(Names, <<",">>).

shard_admin(Set, Node, [Command, Namespace | Args]) ->
    seal_admin(fun() ->
        Ns = pg_namespace(Namespace),
        Name = pg_namespace(Node),
        Roster = list_to_binary(Set),
        Names = binary:split(Roster, <<",">>, [global]),
        Roster = shard_names(Names),
        true = lists:member(Name, Names),
        Scope = {Ns, Roster, Name},
        case {Command, Args} of
            {"--key-check", []} -> maps:get(proof, pg_keys(Scope, aiv_storage()));
            {"--prior-check", [Cipher, Id, Env]} ->
                Old = {list_to_binary(Cipher), list_to_binary(Id), Env, undefined},
                maps:get(proof, pg_keys(Scope, Old));
            {"--verify", []} -> json:encode(#{rows => pg_verify(Ns, Scope)});
            {"--migrate", [Cipher, Id, Env]} ->
                Old = {list_to_binary(Cipher), list_to_binary(Id), Env, undefined},
                json:encode(#{rows => pg_migrate(Ns, {rotate, Old}, Scope)})
        end
    end).

shard_open(Ns, Set) ->
    false = os:getenv("AIV_DATABASE_URL"),
    true = os:unsetenv("AIV_DATABASE_SHARDS"),
    Bytes = unicode:characters_to_binary(Set),
    true = byte_size(Bytes) =< 65536,
    Config = lists:sort(decode(Bytes)),
    Names = lists:map(fun([Name, Url]) when is_binary(Name), is_binary(Url) -> Name end, Config),
    Roster = shard_names(Names),
    Nodes = lists:map(fun([Name, Url]) ->
        Options = pg_url(Url),
        Seal = pg_keys({Ns, Roster, Name}, aiv_storage()),
        Db = pg_ready(Ns, Seal, pg_pool(Options, true)),
        {Name, Db, Options}
    end, Config),
    {shards, Ns, Nodes}.

%% Never hash a document, actor, token, endpoint or encryption key. The
%% project is the transaction boundary for links, indexes and live rooms.
shard_slot(Ns, Key, Count) ->
    <<Slot:64, _/binary>> = crypto:hash(sha256, [<<"aiv/projects/v1">>, 0, Ns, 0, Key]),
    1 + Slot rem Count.

%% Only a top-level collection read visits multiple servers. Hold their
%% grant locks in the same order as the operator. Require the exact same
%% file and epoch even on nodes with no candidate keys. Never serve a
%% partial page or derive a cursor from unauthorized or uncommitted IDs.
shard_page(Nodes, Directory, Ns, Digest, After, Limit, Run) ->
    Count = tuple_size(Nodes),
    Groups = maps:groups_from_list(fun(Key) -> shard_slot(Ns, Key, Count) end,
                                   web_allowed(Directory, Digest, After)),
    Slots = lists:seq(1, Count),
    Fetch = fun Read([], _, Acc) ->
            Rows = lists:sort(fun(A,B) -> maps:get(<<"key">>, A) =< maps:get(<<"key">>, B) end, Acc),
            web_page_result(Rows, Limit);
        Read([Slot | Rest], Expected, Acc) ->
            Run(element(Slot, Nodes), fun(_, _, _, {postgres,_,{_,Seal}} = Live) ->
                Epoch = maps:get(grant_epoch, Seal),
                gate_require(Expected =:= none orelse Epoch =:= Expected),
                Rows = case maps:find(Slot, Groups) of
                    error -> [];
                    {ok, Keys} -> web_page_rows(Keys, Limit, fun doc_project_key/1, Live)
                end,
                Read(Rest, Epoch, Rows ++ Acc)
            end)
    end,
    Fetch(Slots, none, []).
