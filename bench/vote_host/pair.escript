#!/usr/bin/env escript
%%! -noinput
-mode(compile).
-define(VOTE, 'aivapp@@document').
-define(CELL, "aivapp@@document.beam").
-define(PROFILES, ["plain","title","content","both"]).
main(["prepare",Dir,Product,Kit,Gleam]) ->
    data(Dir++"/tools.json",tools(Kit,Gleam)),
    Base = bytes(Product),
    lists:foreach(fun({P,Fields}) ->
        Path = Dir++"/"++P, ok = file:make_dir(Path),
        Spec = binary:replace(Base, <<"[document]">>,
            <<"[document]\nreject_blank = ",(iolist_to_binary(json:encode(Fields)))/binary>>),
        true = Spec =/= Base,
        ok = file:write_file(Path++"/product.toml", Spec)
    end,[{"plain",[]},{"title",[<<"title">>]},{"content",[<<"content">>]},
         {"both",[<<"title">>,<<"content">>]}]);
main(["link",Dir]) -> link_votes(Dir);
main(["sample",Path]) -> sample(Path);
main(["report",Dir,Kit,Gleam]) -> report(Dir,Kit,Gleam).

tools(Kit,Gleam) ->
    #{<<"kit">> => hash(bytes(Kit)), <<"gleam">> => hash(bytes(Gleam)),
      <<"otp">> => list_to_binary(erlang:system_info(otp_release))}.
bytes(Path) -> {ok,B} = file:read_file(Path), B.
hash(B) -> binary:encode_hex(crypto:hash(sha256,B),lowercase).
data(Path,V) -> ok = file:write_file(Path,[json:encode(V),$\n]).
read(Path) -> json:decode(bytes(Path)).

archive(Path) ->
    {ok,S} = escript:extract(Path,[]),
    {archive,A} = lists:keyfind(archive,1,S),
    {ok,Fs} = zip:extract(A,[memory]),
    true = length(Fs) =:= map_size(maps:from_list(Fs)),
    {lists:keydelete(archive,1,S), lists:sort(Fs)}.

stock(P) -> bytes("build/dev/erlang/votepair/ebin/"++P++".beam").

%% Only the module attribute changes before recompilation. No bridge,
%% replacement library or runtime loader is added to the tested archive.
replace_vote(Original, P, Out) ->
    {Launch, Files} = archive(Original),
    {?CELL,Aiv} = lists:keyfind(?CELL,1,Files),
    {"aiv_entry.beam",Host} = lists:keyfind("aiv_entry.beam",1,Files),
    Stock = stock(P), Name = list_to_atom(P),
    {ok,{Name,[{abstract_code,{raw_abstract_v1,Forms}}]}} =
        beam_lib:chunks(Stock,[abstract_code]),
    [{attribute,L,module,Name}] = [F || F={attribute,_,module,_} <- Forms],
    New = [case F of {attribute,L,module,Name} -> {attribute,L,module,?VOTE}; _ -> F end || F <- Forms],
    {ok,?VOTE,Vote} = compile:forms(New,[deterministic,report_errors]),
    ok = exports_and_imports(Stock,Name),
    ok = exports_and_imports(Vote,?VOTE),
    ok = exports_and_imports(Aiv,?VOTE),
    Pair = lists:keyreplace(?CELL,1,Files,{?CELL,Vote}),
    {ok,{_,Archive}} = zip:create("pair.zip", Pair, [memory]),
    ok = escript:create(Out, Launch ++ [{archive,Archive}]),
    %% Re-open the control and compare launch sections and all module bytes.
    %% ZIP metadata can vary independently of the executable payload.
    {Launch,Pair} = archive(Out),
    Rest = lists:keydelete(?CELL,1,Files),
    Rest = lists:keydelete(?CELL,1,Pair),
    #{host_sha256 => hash(Host),launch_sha256 => hash(term_to_binary(Launch)),
      unchanged => maps:from_list([{list_to_binary(N),hash(B)} || {N,B} <- Rest]),
      aiv_package => hash(bytes(Original)), control_package => hash(bytes(Out)),
      aiv_vote => hash(Aiv), stock_vote => hash(Stock), adapted_vote => hash(Vote),
      aiv_bytes => byte_size(Aiv), stock_bytes => byte_size(Stock), adapted_bytes => byte_size(Vote)}.

exports_and_imports(Bin,Name) ->
    {ok,{Name,[{exports,E},{imports,I}]}} = beam_lib:chunks(Bin,[exports,imports]),
    [{main,1},{module_info,0},{module_info,1}] = lists:sort(E),
    [] = I -- [{aiv_json,nonblank,1},{erlang,'=/=',2},{erlang,element,2},{erlang,error,1},
               {erlang,get_module_info,1},{erlang,get_module_info,2}],
    ok.

link_votes(Dir) ->
    lists:foreach(fun(P) ->
        Base = Dir++"/"++P, Original = Base++"/service/build/document.escript",
        #{<<"access">> := #{<<"vote">> := <<"predicate">>}} = read(Base++"/recipe.json"),
        Domain = bytes("src/domain.gleam"),
        Domain = bytes(Base++"/service/src/domain.aivl"),
        data(Base++"/pair.json",replace_vote(Original, P, Base++"/stock.escript"))
    end, ?PROFILES),
    Base = Dir++"/plain",
    data(Base++"/mutation.json",replace_vote(Base++"/service/build/document.escript","mutant", Base++"/mutant.escript")).

cases() ->
    Text = [<<>>,<<" ">>,<<"  ">>,<<"A">>,<<" A ">>,<<"0">>],
    [{document,S,T,C} || S <- [draft,published], T <- Text, C <- Text].

sample(Path) ->
    code:del_path("."),
    {_,Files} = archive(Path),
    lists:foreach(fun({F,B}) ->
        N = list_to_atom(filename:rootname(F)),
        {module,N} = code:load_binary(N,F,B)
    end,Files),
    Rows = cases(), 72 = length(Rows),
    Votes = [?VOTE:main(Row) || Row <- Rows],
    true = lists:all(fun is_boolean/1,Votes),
    %% Compare the rebased module to the untouched stock BEAM on the same
    %% corpus. Both use the exact same linked text helper when required.
    case filename:basename(Path) of
        "document.escript" -> ok;
        Other ->
            P = case Other of "mutant.escript" -> "mutant";
                              "stock.escript" -> filename:basename(filename:dirname(Path)) end,
            N = list_to_atom(P),
            {module,N} = code:load_binary(N, P++".beam", stock(P)),
            Votes = [N:main(Row) || Row <- Rows]
    end,
    io:put_chars([json:encode(Votes),$\n]).

report(Dir,Kit,Gleam) ->
    Tools = tools(Kit,Gleam), Tools = read(Dir++"/tools.json"),
    Result = maps:from_list([begin
        Base = Dir++"/"++P, Votes = read(Base++"/aiv.json"),
        72 = length(Votes),
        Stock = read(Base++"/stock.json"),
        Differences = [R || {R,A,G} <- lists:zip3(cases(),Votes,Stock), A =/= G],
        [] = Differences,
        Count = length([ok || true <- Votes]),
        Count = case P of "plain" -> 50; "both" -> 18; _ -> 30 end,
        {list_to_binary(P),#{pairs => length(Votes),accepted => Count,differences => length(Differences),
          binaries => read(Base++"/pair.json")}}
    end || P <- ?PROFILES]),
    Old = read(Dir++"/plain/aiv.json"),
    Mut = read(Dir++"/plain/mutant.json"),
    Diff = [{R,A,B} || {R,A,B} <- lists:zip3(cases(),Old,Mut), A =/= B],
    10 = length(Diff),
    10 = length([ok || {_,false,true} <- Diff]),
    [{{document,draft,<<" ">>,<<>>},false,true}|_] = Diff,
    Summary = #{tools => Tools, profiles => Result, cases_sha256 => hash(term_to_binary(cases())),
       mutation => #{differences => length(Diff),witness => [<<"Draft">>,<<" ">>,<<>>],
                     binaries => read(Dir++"/plain/mutation.json")}},
    data(Dir++"/result.json",Summary),
    io:put_chars([json:encode(Summary),$\n]).
