#!/usr/bin/env escript
%% Usage: places.escript FOLDER, with a folder of generated Erlang for each program.
-mode(compile).

main([Root]) ->
    ok = io:setopts([{encoding, unicode}]),
    {ok, Programs} = file:list_dir(Root),
    All = [{Program, places(filename:join(Root, Program))} || Program <- lists:sort(Programs)],
    %% A library that several programs have in them counts once.
    {Found, _} = lists:mapfoldl(fun({Program, {Functions, Loops, Places}}, Seen) ->
        New = [Place || Place <- Places, not lists:member(Place, Seen)],
        {{Program, Functions, Loops, New}, New ++ Seen}
    end, [], All),
    [io:format("~ts · ~ts~n", [Program, Text]) || {Program, _, _, Places} <- Found, Text <- Places],
    Texts = lists:append([Places || {_, _, _, Places} <- Found]),
    Has = fun(Part) -> length([T || T <- Texts, string:find(T, Part) =/= nomatch]) end,
    io:format("~b programs, ~b functions with parameters, ~b loops of one function, ~b loops of several (not looked at)~n",
        [length(Found), lists:sum([F || {_, F, _, _} <- Found]), lists:sum([L || {_, _, {L, _}, _} <- Found]),
         lists:sum([R || {_, _, {_, R}, _} <- Found])]),
    io:format("~b places in a loop that goes on, ~b where the loop ends, ~b in a function that each step calls~n",
        [Has("goes on after"), Has("only where"), Has("each step calls")]).

places(Folder) ->
    {ok, Files} = file:list_dir(Folder),
    Effects = effects(Folder),
    All = maps:from_list(lists:append([begin
        {ok, Forms} = epp:parse_file(filename:join(Folder, File), []),
        {attribute, _, module, Module} = lists:keyfind(module, 3, Forms),
        [{{Module, F, A}, {Args, calls(Module, Body, [])}} || {function, _, F, A, [{clause, _, Args, _, Body}]} <- Forms, A > 0]
    end || File <- lists:sort(Files), filename:extension(File) =:= ".erl", File =/= "aivapp@@machine.erl"])),
    Loops = [Loop || Loop <- lists:sort(maps:keys(All)), own(Loop, All) =/= []],
    {map_size(All), {length(Loops), rings(All)}, lists:usort(lists:append([found(Loop, All, Effects) || Loop <- Loops]))}.

%% The functions with an effect: what the Kit says, and what a header says.
effects(Folder) ->
    Said = case file:read_file(filename:join(Folder, "effects.json")) of
        {ok, <<${, _/binary>> = Json} -> maps:get(<<"effects">>, json:decode(Json), #{});
        _ -> #{}
    end,
    {ok, Source} = file:read_file(filename:join(Folder, "source")),
    Headers = case re:run(Source, "^([a-z][a-z0-9_]*)[^=\\n]*![A-Z]", [global, multiline, {capture, [1], binary}]) of
        {match, Names} -> lists:append(Names);
        nomatch -> []
    end,
    [Name || {Name, [_ | _]} <- maps:to_list(Said)] ++ Headers.

acts(Module, Name, Effects) ->
    Module =:= "machine" orelse lists:member(iolist_to_binary([Module, ".", atom_to_list(Name)]), Effects)
        orelse lists:member(atom_to_binary(Name), Effects).

name(Module) ->
    case atom_to_list(Module) of
        "aivapp@@" ++ Own -> lists:flatten(string:replace(Own, "@", "/", all));
        Other -> Other
    end.

%% Loops of several functions that call each other. This count does not look into them.
rings(All) ->
    Graph = digraph:new(),
    [digraph:add_vertex(Graph, Function) || Function <- maps:keys(All)],
    [digraph:add_edge(Graph, Function, {M, F, length(Given)})
        || {Function, {_, Calls}} <- maps:to_list(All), {{M, F}, Given, _} <- Calls, is_map_key({M, F, length(Given)}, All)],
    length([Ring || [_, _ | _] = Ring <- digraph_utils:cyclic_strong_components(Graph)]).

%% The calls of a function to itself.
own({M, F, A} = Function, All) ->
    {_, Calls} = maps:get(Function, All),
    [{Given, Path} || {{Module, Name}, Given, Path} <- Calls, Module =:= M, Name =:= F, length(Given) =:= A].

%% The parameters that every call of the function to itself passes on as they are.
same(Function, All) ->
    {Args, _} = maps:get(Function, All),
    Own = own(Function, All),
    [V || {I, {var, _, V}} <- lists:enumerate(Args), V =/= '_', lists:all(fun({Given, _}) -> var(lists:nth(I, Given)) =:= V end, Own)].

%% In the loop itself, and in the functions that each step of the loop calls.
found(Loop, All, Effects) ->
    {_, Calls} = maps:get(Loop, All),
    Same = same(Loop, All),
    Own = own(Loop, All),
    Direct = [place(Loop, Loop, Call, case again(Path, Own) of true -> "in the loop, which goes on after it"; false -> "in the loop, only where it ends" end)
        || {_, _, Path} = Call <- fits(Loop, Calls, Same, Effects)],
    Direct ++ [place(Loop, In, Call, "in a function that each step calls")
        || {Callee, Given, Path} <- Calls, again(Path, Own), {In, Call} <- deeper(Loop, Callee, Given, Same, All, Effects, [Loop])].

%% Follow a call with the parameters that get a fixed value from it.
deeper(Loop, {M, F}, Given, Same, All, Effects, Seen) ->
    Function = {M, F, length(Given)},
    case not lists:member(Function, Seen) andalso maps:find(Function, All) of
        {ok, {Args, Calls}} ->
            Kept = [V || {{var, _, V}, Arg} <- lists:zip(Args, Given), V =/= '_', fixed(Arg, Same)],
            Own = case own(Function, All) of [] -> Kept; _ -> [V || V <- Kept, lists:member(V, same(Function, All))] end,
            [{Function, Call} || Call <- fits(Function, Calls, Own, Effects)] ++
                lists:append([deeper(Loop, Callee, Next, Own, All, Effects, [Function | Seen]) || {Callee, Next, _} <- Calls]);
        _ -> []
    end.

%% The calls without effects whose arguments are all fixed. A call with constants only counts too.
fits({M, F, A}, Calls, Same, Effects) ->
    [Call || {Callee, Given, _} = Call <- Calls, Given =/= [], {Callee, length(Given)} =/= {{M, F}, A},
        pure(Callee, Effects), lists:all(fun(Arg) -> fixed(Arg, Same) end, Given)].

again(Path, Own) -> lists:any(fun({_, Other}) -> not apart(Path, Other) end, Own).

var({var, _, V}) -> V;
var(_) -> none.

%% Aiv makes these calls itself: a field of a record, a template or a value that it keeps.
pure({erlang, _}, _) -> false;
pure({'aiv@$template', _}, _) -> false;
pure({aiv_value, _}, _) -> false;
pure({M, G}, Effects) -> not acts(name(M), G, Effects).

%% A parameter that never changes, a definition without parameters or a constant.
fixed({var, _, V}, Same) -> lists:member(V, Same);
fixed({call, _, _, []}, _) -> true;
fixed({tuple, _, All}, Same) -> lists:all(fun(One) -> fixed(One, Same) end, All) andalso not varies(All);
fixed({cons, _, H, T}, Same) -> fixed(H, Same) andalso fixed(T, Same) andalso not varies([H, T]);
fixed({bin, _, All}, _) -> lists:all(fun({bin_element, _, {string, _, _}, _, _}) -> true; (_) -> false end, All);
fixed({op, _, '-', {integer, _, _}}, _) -> true;
fixed(Term, _) -> lists:member(element(1, Term), [atom, integer, float, string, nil]).

%% A record or a list that is built of parameters is an expression and not a constant.
varies(All) -> lists:any(fun({var, _, _}) -> true; (_) -> false end, All).

place({M, F, _}, {In, G, _}, {{T, Target}, Given, _}, Where) ->
    lists:flatten(io_lib:format("~s.~s calls ~s.~s(~s) · ~s~s", [name(In), G, name(T), Target,
        lists:join(", ", [erl_pp:expr(Arg) || Arg <- Given]), Where,
        case {M, F} of {In, G} -> ""; _ -> io_lib:format(" · loop ~s.~s", [name(M), F]) end])).

%% Two places are apart if they are in different rows of the same case.
apart([{row, Case, A} | _], [{row, Case, B} | _]) when A =/= B -> true;
apart([Same | A], [Same | B]) -> apart(A, B);
apart(_, _) -> false.

%% Each call with a known target, its arguments and the rows around it.
calls(M, Forms, Path) when is_list(Forms) -> lists:append([calls(M, Form, Path) || Form <- Forms]);
calls(M, {'case', L, Subject, Clauses}, Path) ->
    Case = {L, erlang:phash2(Clauses)},
    calls(M, Subject, Path) ++ lists:append([calls(M, [Guards, Body], Path ++ [{row, Case, I}])
        || {I, {clause, _, _, Guards, Body}} <- lists:enumerate(Clauses)]);
calls(M, {call, _, {atom, _, G}, Args}, Path) -> [{{M, G}, Args, Path} | calls(M, Args, Path)];
calls(M, {call, _, {remote, _, {atom, _, Other}, {atom, _, G}}, Args}, Path) -> [{{Other, G}, Args, Path} | calls(M, Args, Path)];
calls(M, Form, Path) when is_tuple(Form) -> calls(M, tl(tuple_to_list(Form)), Path);
calls(_, _, _) -> [].
