
%% A check of the comparison itself, for twice_sweep.rs. Whenever an act stores a record, one of its
%% fields gets something that follows from one private field of a record that the act has seen. That
%% is done where the host has stored it, for every act, every such field and every field of the
%% record in turn. A line has to name everybody who can read the copy and not the source, and no
%% line may come if nobody can. The answer is a list of texts, where the walk expects the acts of
%% which the service stored nothing.
twice_sweep(World) ->
    Known = [Pair || {{walk_known, _}, _} = Pair <- get()],
    ets:new(twice_sweep, [named_table, public, bag]),
    persistent_term:put(twice_base, World),
    persistent_term:put(twice_plan, none),
    Units = [{page, Person, Page} || {{walk_shape, Person, _}, Pages} <- lists:sort(get()), Page <- Pages]
        ++ [{json, Person, Kind} || Person <- walk_people(), Person =/= nobody, Kind <- walk_kinds()],
    %% A copy that an erasure leaves is told apart from who learns something, and nobody looks at it here.
    Run = fun() ->
        {All, Count} = twice_merge(walk_parallel(fun(Unit) -> twice_unit(World, Unit) end, Units, Known)),
        {[Flow || #{what := What} = Flow <- All, What =/= keeps], Count}
    end,
    {Before, Runs} = Run(),
    %% What the program itself gives away already says nothing about a copy.
    Said = [{Of, Field} || #{name := {Of, _}, field := Field} <- Before],
    Acts = [{Act, Kind} || {stored, Kind, Act} <- lists:sort(maps:keys(Runs))],
    %% From the record that changes, from one that the act asks for, and from another one of its kind
    %% that the page shows, as one task into the next.
    Plans = [{Act, Kind, Into, {other, Kind}, Field} || {Act, Kind} <- Acts, is_map_key(Act, twice_acts()), {Into, _} <- twice_fields(Kind),
                                                        {Field, _} <- twice_fields(Kind), not lists:member({Kind, Field}, Said)]
        ++ [{Act, Kind, Into, Of, Field} || {Act, Kind} <- Acts, {Into, _} <- twice_fields(Kind), Of <- walk_kinds(), {Field, _} <- twice_fields(Of),
                                            {Of, Field} =/= {Kind, Into}, not lists:member({Of, Field}, Said)],
    Tried = [Plan || {At, Plan} <- lists:enumerate(Plans), At rem ?SWEEP_EVERY =:= 0],
    Told = [begin
        persistent_term:put(twice_plan, Plan), ets:delete_all_objects(twice_sweep),
        {Flows, _} = Run(),
        %% Somebody who has seen two values of the copy, or one and nothing.
        Notice = lists:usort([Reader || {Reader, _} = Who <- lists:usort([Who || {Who, _} <- ets:tab2list(twice_sweep)]),
                                        length(lists:usort(ets:lookup(twice_sweep, Who))) > 1]),
        Source = case Of of {other, One} -> One; _ -> Of end,
        Named = lists:usort(lists:append([Readers || {{_, Own, _, _, _, Readers, _, _}, Ways} <- twice_ways(World, Flows), Own =:= Source,
                                                     lists:keymember(Field, 1, Ways)])),
        {Plan, Notice, Named}
    end || {_, _, _, Of, Field} = Plan <- Tried],
    Text = fun(What, {Act, Kind, Into, Of, Field}, Who) ->
        iolist_to_binary(io_lib:format("~ts: ~ts of ~ts writes ~ts of ~0p into ~ts, ~0p", [What, Act, Kind, Field, Of, Into, Who]))
    end,
    Noticed = [One || {_, [_ | _], _} = One <- Told],
    Never = [Text(<<"MISSED">>, Plan, Missed) || {Plan, Notice, Named} <- Noticed, not lists:member(none, Named), Missed <- [Notice -- Named], Missed =/= []]
        ++ [Text(<<"FALSE">>, Plan, Named) || {Plan, [], [_ | _] = Named} <- Told]
        ++ [iolist_to_binary(io_lib:format("~b of ~b copies tried, ~b that somebody can notice", [length(Told), length(Plans), length(Noticed)]))],
    [json:encode(#{never => Never, whole => true}), $\n].

twice_spoil(World, Person, #{act := Act, kind := Kind} = Form, {Own, _} = Name, Next) ->
    case persistent_term:get(twice_plan) of
        {Act, Kind, Into, Of, Field} when Own =:= Kind ->
            Asked = [Full || {One, _} = Full <- get(twice_loaded), One =:= Of, Full =/= Name],
            %% Only a form of a page has a page that shows something. A request in JSON has none.
            Shown = [One || is_map_key(value, Form), {{Kind1, _} = One, _} <- lists:reverse(get(walk_read)), {other, Kind1} =:= Of, One =/= Name],
            Sources = case is_map_key(Name, World) andalso Of =:= Kind of
                _ when is_tuple(Of) -> lists:sublist(Shown, 1);
                true -> [Name];
                false -> [lists:last(Asked) || Asked =/= []]
            end,
            case [{From, map_get(Field, element(1, map_get(From, World)))} || From <- Sources, is_map_key(From, World)] of
                [{From, Secret}] ->
                    {_, Shape} = lists:keyfind(Into, 1, element(4, own_shape(Kind))),
                    Now = Next#{Into := twice_spoiled(Shape, Secret, map_get(Field, element(1, map_get(From, persistent_term:get(twice_base)))))},
                    After = World#{Name => {Now, mine}},
                    Knows = twice_reads(World, Person, From, Field),
                    Somebody = [Right || Right <- twice_rights(After, Name), not twice_reads(World, Right, From, Field), not twice_reads(After, Right, From, Field),
                                         not (Knows andalso Right =:= {Name, owner} andalso (not is_map_key(Name, World) orelse twice_role(World, Person, Name) =:= owner))],
                    [ets:insert(twice_sweep, {{twice_where(World, Right, From), Name}, case twice_reads(After, Right, Name, Into) of true -> map_get(Into, Now); false -> nothing end})
                     || Right <- Somebody],
                    {stored, Name, Now};
                [] -> {stored, Name, Next}
            end;
        _ -> {stored, Name, Next}
    end.

%% Another secret gives another value. Of a type with few values, the one of the walk's own store
%% gives the last one and each other secret the first one. In the blog the last one publishes the
%% post. The other way round a stranger would see it for every secret but one, which says next to
%% nothing, and the comparison leaves that out on purpose.
twice_spoiled(string, Secret, _) -> iolist_to_binary(io_lib:format("~0tp", [Secret]));
twice_spoiled(int, Secret, _) -> erlang:phash2(Secret, 1000000) + 1;
twice_spoiled(bool, Secret, Base) -> Secret =:= Base;
twice_spoiled({enum, _, All}, Secret, Base) -> element(1, case Secret of Base -> lists:last(All); _ -> hd(All) end);
twice_spoiled({nullable, Shape}, Secret, Base) -> twice_spoiled(Shape, Secret, Base);
twice_spoiled({list, {record, _, _, Fields}}, Secret, Base) -> [#{Name => twice_spoiled(Shape, Secret, Base) || {Name, Shape} <- Fields}];
twice_spoiled({list, Shape}, Secret, Base) -> [twice_spoiled(Shape, Secret, Base)];
twice_spoiled({key, _}, Secret, _) -> <<"k", (integer_to_binary(erlang:phash2(Secret, 1000000)))/binary>>.
