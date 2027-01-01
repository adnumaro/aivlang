%% Who learns what. `aivk walk` asks for this when it has gone through the pages (walk.hrl).
%%
%% The same person does the same thing in several stores. They are equal but for one field of one
%% record, which has another value in each. Whoever may not read that field and gets different
%% answers has learned something about it from the program.
%%
%% The same runs say something else too. If an act stores what one field says in another one, and the two are
%% not about the same person, the erasure of the first person leaves it there. That is no question of who
%% reads what, so it also counts for a field that everybody may read, and for what somebody types into an
%% operation that writes it into both.
%%
%% Nothing here is written for one program. The kinds, the fields, who reads them, the acts and the
%% operations come from what the Kit generates for the host, and what is stored comes from the
%% host's own functions. Only those that ask PostgreSQL have another answer here, which
%% runtime::walked puts before them. The Kit adds twice_literals/1, the texts and the numbers that
%% the functions behind a page or a kind compare, twice_runs/0, the rule and the operations of each
%% kind with the function in the source, and twice_acts/0, the name of each act there
%% (tools/cli/src/judge/twice.rs).
-ifndef(AIV_WEB).
twice(_) -> <<>>.
-else.

%% The values of one field at most. A text or a number that the program compares always counts.
-define(TWICE_VALUES, 12).
%% So few fields change one by one at once, and more of them all together first.
-define(TWICE_ALONE, 3).
%% The stores with two other fields that an act gets which the service has refused.
-define(TWICE_NEAR, 1000).

%% One line for each way that a field goes, and the last one for what the service never stored.
twice(World) ->
    Known = [Pair || {{walk_known, _}, _} = Pair <- get()],
    Units = [{page, Person, Page} || {{walk_shape, Person, _}, Pages} <- lists:sort(get()), Page <- Pages]
        ++ [{json, Person, Kind} || Person <- walk_people(), Person =/= nobody, Kind <- walk_kinds()],
    {All, Runs} = twice_merge(walk_parallel(fun(Unit) -> twice_unit(World, Unit) end, Units, Known)),
    {Kept, Flows} = lists:partition(fun(#{what := What}) -> What =:= keeps end, All),
    %% A rule that refuses every change of a record can mean it.
    Never = lists:uniq([case twice_acts() of #{Act := Name} -> Name; _ -> twice_function(Kind, Act) end || {{stored, Kind, Act}, 0} <- lists:sort(maps:to_list(Runs)), Act =/= <<"main">>]),
    Lines = [twice_line(Way, Runs) || Way <- twice_ways(World, Flows)] ++ twice_keeps(Kept),
    [[json:encode(Line), $\n] || Line <- Lines ++ [#{never => Never, whole => get(walk_stopped) =:= undefined andalso not persistent_term:get(walk_stopped, false)}]].

%% ---- One page of one person, or everything that a person can ask of one kind in JSON

twice_unit(World, {page, Person, Page}) ->
    %% A record with another name has its page at another address, and a link leads there.
    Do = fun(Store, Moved) -> twice_open(Store, Person, Moved(Page)) end,
    twice_each(World, Person, [], {page, page_tag_of(Page)}, Do, {page, page_name(Page), Page});
%% Somebody reads a record in JSON, changes something and sends it back, or asks an operation. So
%% this has whatever the rule and the operations take, also where no page offers it.
twice_unit(World, {json, Person, Kind}) ->
    Says = fun(Name) -> {Value, Whose} = maps:get(Name, World), {Whose, iolist_to_binary(walk_said(Kind, Value))} end,
    Names = lists:sort([Name || {Own, _} = Name <- maps:keys(World), Own =:= Kind]),
    twice_merge([twice_each(World, Person, [Name], {kind, Kind}, fun(Store, _) -> #{what => json, read => [Name], sites => [], forms => twice_requests(Store, Person, Name)} end, {json, Kind, none})
                 || Same <- lists:usort([Says(Name) || Name <- Names]), Name <- lists:sublist([Name || Name <- Names, Says(Name) =:= Same], 1)]).

%% The store of the walk, and for each act that the service refuses there the nearest one in which
%% it does not. An act that is always refused shows nothing.
twice_each(World, Person, Names, What, Do, From) ->
    Still = fun(Page) -> Page end,
    #{read := Read, forms := Forms} = First = Do(World, Still),
    {Texts, Numbers} = lists:unzip([twice_literals(Of) || Of <- [What | [{kind, Kind} || #{kind := Kind} <- Forms]]]),
    Words = {lists:usort(lists:append(Texts)), lists:usort(lists:append(Numbers))},
    {Loaded, Near} = lists:unzip([twice_nearest(World, Person, Form, Words) || Form <- Forms]),
    twice_merge([twice_sources(Store, Person, twice_some(Names ++ Read ++ lists:append(Loaded)), Words, Page, Do, From)
                 || {Store, Page} <- [{World, First} | [{Store, Do(Store, Still)} || Store <- lists:uniq(lists:append(Near))]]]).

%% The records that the act asks for, and the store with one or two other fields in them.
twice_nearest(World, Person, #{open := Open} = Form, Words) ->
    Several = [#{} | [#{Name => Value} || {Name, Shape} <- Open, Value <- walk_few(Shape)]],
    Takes = fun(Store) -> lists:any(fun(Typed) -> element(1, twice_send(Store, Person, Form, Typed)) =:= stored end, Several) end,
    First = twice_send(World, Person, Form, #{}),
    Loaded = [Name || Name <- lists:uniq(get(twice_loaded)), is_map_key(Name, World)],
    Change = fun(Store) -> [Store#{Name := {Value#{Field := Other}, Whose}}
        || {Kind, _} = Name <- Loaded, {Value, Whose} <- [map_get(Name, Store)], {Field, Shape} <- twice_fields(Kind),
           Other <- lists:sublist(twice_others(Kind, Value, Field, Shape, Words), 6)] end,
    %% No field gives somebody a right. So only what the rule or an operation has refused can turn out
    %% in another way, and two changes at once are tried a certain number of times.
    Near = case element(1, First) =:= stored orelse element(2, First) =:= 403 orelse Takes(World) of
        true -> [];
        false ->
            One = Change(World),
            Two = fun() -> lists:sublist(lists:append([Change(Store) || Store <- lists:sublist(One, ?TWICE_NEAR)]), ?TWICE_NEAR) end,
            case lists:search(Takes, One) of
                {value, Store} -> [Store];
                false -> case lists:search(Takes, Two()) of {value, Store} -> [Store]; false -> [] end
            end
    end,
    %% An order of an empty cart asks for no product. Only the store in which the act succeeds shows
    %% everything that it asks for.
    {Loaded ++ [Name || Store <- Near, Typed <- Several, Name <- begin twice_send(Store, Person, Form, Typed), lists:uniq(get(twice_loaded)) end], Near}.

%% The service never moves a record into another one, and whoever reads it knows where it lies.
twice_fields(Kind) ->
    {record, _, _, Fields} = own_shape(Kind),
    case walk_within(Kind) of {Place, _} -> lists:keydelete(Place, 1, Fields); none -> Fields end.

%% ---- What a page gives: its tree, the addresses of other sites and the acts that it offers

twice_open(World, Person, Page) ->
    Ran = twice_sure(fun() ->
        put(walk_read, []),
        page_run(fun() -> case own_view(Page) of {ok, Html} -> {ok, Html}; {error, _} -> lost end end, walk_reader(World, Person), walk_offer(World, Person))
    end),
    Read = lists:reverse([Name || {Name, _} <- get(walk_read)]),
    case Ran of
        {ok, {html, _, _, Head, Before, Main, After} = Html} ->
            Offer = walk_offer(World, Person),
            All = twice_nodes([Head, Before, Main, After], <<>>),
            %% The walk has no record inside another one and no agreement of other people.
            Forms = [twice_form(Act, Place, Open, Label, Pressed, Options) || {act, Place, Act, Open, Label, Pressed, Options} <- All, Does <- [element(2, own_act(page_tag_of(Act)))],
                                                                     is_tuple(Does), lists:member(element(1, Does), [change, create, operation]), Offer({offers, Act}) =:= {ok, true}],
            #{what => Html, read => Read, sites => [{What, Url, Place} || {site, Place, What, Url} <- All], forms => twice_count(Forms, #{})};
        Other -> #{what => Other, read => Read, sites => [], forms => []}
    end.

%% A busy computer can stop a view or an operation that takes no time, and then two stores would
%% differ for nothing. So whatever stopped runs again, and the last answer counts. If that one has
%% stopped too, nobody has seen all of the program, and the walk says so.
twice_sure(Run) -> twice_sure(Run, 3).
twice_sure(Run, Left) ->
    Ran = Run(),
    case walk_stopped(Ran) of
        true when Left > 1 -> twice_sure(Run, Left - 1);
        true -> persistent_term:put(walk_stopped, true), Ran;
        false -> Ran
    end.

%% The rows of a list have a button each from one place in the source. The records that it is about
%% tell them apart, and a number if there are several for the same ones.
twice_count([], _) -> [];
twice_count([#{place := Place, value := Act} = Form | Rest], Seen) ->
    About = [Key || is_tuple(Act), {key, Key} <- tuple_to_list(Act)],
    N = maps:get({Place, About}, Seen, 0) + 1,
    [Form#{nth => {About, N}} | twice_count(Rest, Seen#{{Place, About} => N})].

%% Some page lacks a button of the first one and has another one from the same place. If no page has
%% two from there, the program has picked the record, and all of them are the same button. In a list
%% the rows have moved if the changed record gets or loses its own button. Whoever sees them picks a
%% row by what it says, so there the button of another record says nothing by coming or going. If the
%% changed record keeps what it has, something else decides about the other rows, and that counts.
twice_same([First | Others] = Pages, {_, Key}) ->
    Names = fun(#{forms := Forms}) -> [{Place, Nth} || #{place := Place, nth := Nth} <- Forms] end,
    Places = fun(All) -> lists:usort([Place || {Place, _} <- All]) end,
    Own = Names(First),
    case lists:usort([Place || Page <- Others, One <- [Names(Page)], Place <- Places(One -- Own), lists:member(Place, Places(Own -- One))]) of
        [] -> Pages;
        Moved ->
            All = lists:map(Names, Pages),
            Lists = [Place || Place <- Moved, lists:any(fun(One) -> length([x || {At, _} <- One, At =:= Place]) > 1 end, All)],
            Rows = [Place || Place <- Lists, twice_differ([[Nth || {At, {About, _} = Nth} <- One, At =:= Place, lists:member(Key, About)] || One <- All])],
            [Page#{forms := [case lists:member(Place, Moved -- Lists) of true -> Form#{nth := proplists:get_value(Place, Own)}; false -> Form end
                             || #{place := Place, nth := Nth} = Form <- Forms,
                                not lists:member(Place, Rows) orelse lists:member(Key, element(1, Nth)) orelse lists:all(fun(One) -> lists:member({Place, Nth}, One) end, All)]}
             || #{forms := Forms} = Page <- Pages]
    end.

twice_form(Act, Place, Open, Label, Pressed, Options) ->
    {Name, Does, Fields} = own_act(page_tag_of(Act)),
    %% A field that can be missing has a control for the value without its Ok.
    Chosen = fun(Shape, Value) -> page_value(case Shape of {nullable, Own} -> Own; _ -> Shape end, Value) end,
    Given = #{Field => case {Pressed, element(At, Act)} of
        {#{Field := Value}, _} -> Chosen(Shape, Value);
        {_, '$blank'} -> hd(walk_values(Shape));
        {_, Value} -> page_value(Shape, Value)
    end || {Field, At, Shape} <- Fields},
    #{place => Place, act => Name, does => twice_does(Does), kind => element(2, Does), label => Label, given => Given, value => Act,
      about => case Does of {create, _, _, _} -> new; _ -> {element(2, Does), element(2, element(element(tuple_size(Does), Does), Act))} end,
      open => [{Field, Shape} || {Field, _, Shape} <- Fields, lists:member(Field, Open)],
      options => [{Field, At, Chosen(Shape, Value), Words} || {Field, At, Value, Words} <- Options, {Own, _, Shape} <- Fields, Own =:= Field], intent => fun(Sent) -> twice_intent(Does, Act, Sent) end}.

%% A choice is a button with one value, if that value comes from a record. One that every store offers does
%% not, so a list in the source costs no run, and one that only gets shorter is no copy of anything.
twice_chosen(Pages) ->
    Rows = [{{Place, Nth, Field}, At, Value, Page} || {Page, #{forms := Forms}} <- lists:enumerate(Pages), #{place := Place, nth := Nth} = Form <- Forms,
                                                      {Field, At, Value, _} <- maps:get(options, Form, [])],
    Where = maps:groups_from_list(fun({List, _, Value, _}) -> {List, Value} end, fun({_, _, _, Page}) -> Page end, Rows),
    Some = maps:groups_from_list(fun({Pick, _}) -> Pick end, fun({_, Value}) -> Value end,
        [{{List, At}, Value} || {List, At, Value, _} <- Rows, length(lists:usort(map_get({List, Value}, Where))) < length(Pages)]),
    Lists = maps:groups_from_list(fun({List, _}) -> List end, [Pick || Pick := Values <- Some, twice_differ(Values)]),
    Picks = maps:from_keys(lists:append([lists:sublist(lists:sort(Own), ?TWICE_VALUES) || _ := Own <- Lists]), true),
    [Page#{forms := Forms ++ [Form#{nth := {Nth, Field, At}, given := Given#{Field := Value}, open := lists:keydelete(Field, 1, Open), choice => Words}
                              || #{place := Place, nth := Nth, given := Given, open := Open} = Form <- Forms, {Field, At, Value, Words} <- maps:get(options, Form, []),
                                 is_map_key({{Place, Nth, Field}, At}, Picks)]}
     || #{forms := Forms} = Page <- Pages].

%% What decides about it: an operation of the program, or the rule.
twice_does({operation, _, Run, _}) -> Run;
twice_does({create, _, input, _}) -> <<"create">>;
twice_does(_) -> <<"main">>.

twice_intent({change, Kind, At}, Act, Given) -> {change, Kind, element(2, element(At, Act)), <<"twice">>, 1, Given};
twice_intent({operation, Kind, Name, At}, Act, Given) -> {operation, Kind, Name, element(2, element(At, Act)), <<"twice">>, 1, twice_input(Given)};
twice_intent({create, Kind, value, _}, _, Given) -> {create, Kind, <<"twice">>, {value, Given}};
twice_intent({create, Kind, input, _}, _, Given) -> {create, Kind, <<"twice">>, {input, twice_input(Given)}}.

twice_input(Given) when map_size(Given) =:= 0 -> none;
twice_input(Given) -> Given.

twice_nodes(Nodes, At) when is_list(Nodes) -> lists:append([twice_nodes(Node, At) || Node <- Nodes]);
%% What somebody can press, with its words. A button that is out of use asks nothing, and what stands
%% in it is on the page all the same.
twice_nodes({button, {ask, Act, _, _}, Inside}, At) ->
    Place = twice_place(Inside, At),
    [{act, Place, Act, [], twice_words(Inside), #{}, []} || twice_works(Inside)] ++ twice_nodes(Inside, Place);
%% Each html.choose is a button of its own, which gives its field one value.
twice_nodes({form, {ask, Act, _, _}, Inside}, At) ->
    Place = twice_place(Inside, At),
    Flat = twice_flat(Inside),
    Open = [Field || {control, _, Field, _, _, _} <- Flat],
    Submits = [Own || {submit, Own} <- Flat],
    Chooses = [Own || {choose, _, _, _} = Own <- Flat],
    Works = [Own || Own <- Submits, twice_works(Own)],
    [{act, Place, Act, Open, iolist_to_binary([twice_words(Own) || Own <- Works]), #{}, lists:append([twice_options(Own) || Own <- Flat])} || Works =/= [] orelse Submits ++ Chooses =:= []]
        ++ [{act, twice_place(Own, Place), Act, lists:delete(Field, Open), twice_words(Own), #{Field => Value}, []} || {choose, Field, Value, Own} <- Chooses, twice_works(Own)]
        ++ twice_nodes(Inside, Place);
%% What a choice of a group holds, and what stands around the label, the hint or the error of a field.
%% The value of the choice goes with its form (twice_options).
twice_nodes({pick, _, Inside}, At) -> twice_nodes(Inside, twice_place(Inside, At));
twice_nodes({beside, _, _, Inside}, At) -> twice_nodes(Inside, twice_place(Inside, At));
twice_nodes({anchor, {url, Url}, Inside}, At) -> Place = twice_place(Inside, At), twice_site(link, Url, Place) ++ twice_nodes(Inside, Place);
twice_nodes({image, {url, Url}, _, Inside}, At) -> twice_site(picture, Url, twice_place(Inside, At));
twice_nodes({icon, {url, Url}}, At) -> twice_site(icon, Url, At);
twice_nodes({preview, {url, Url}, _}, At) -> twice_site(preview, Url, At);
%% No style sheet of another site ever comes, and an address in any other part counts as a link.
twice_nodes({stylesheet, _}, _) -> [];
twice_nodes({url, Url}, At) -> twice_site(link, Url, At);
twice_nodes(Node, At) when is_tuple(Node) -> twice_nodes([Own || Own <- tuple_to_list(Node), is_list(Own) orelse is_tuple(Own)], twice_place(lists:append([Own || Own <- tuple_to_list(Node), is_list(Own)]), At));
twice_nodes(_, _) -> [].

%% The choices of a list or of a group: the field, which one of them it is, its value and its words. A box
%% that is alone among those of its list gives a list with one value.
twice_options({control, select, Field, _, All, _}) -> [{Field, At, Value, Words} || {At, {choice, Value, Words}} <- lists:enumerate(All)];
twice_options({control, Kind, Field, _, _, Own}) ->
    [{Field, At, case Kind of ticks -> [Value]; _ -> Value end, twice_words(Inside)} || {At, {pick, Value, Inside}} <- lists:enumerate(twice_picks(Own))];
twice_options(_) -> [].

%% The form visits every control once. A group can put a choice inside a div, or put another
%% group between two choices. That other group owns all the choices inside it.
twice_picks({pick, _, _} = Pick) -> [Pick];
twice_picks({control, _, _, _, _, _}) -> [];
twice_picks(Nodes) when is_list(Nodes) -> lists:append([twice_picks(Node) || Node <- Nodes]);
twice_picks(Node) when is_tuple(Node) -> lists:append([twice_picks(Own) || Own <- tuple_to_list(Node), is_list(Own)]);
twice_picks(_) -> [].

%% The policy of the page stops every image of a site that the contract does not list, and every
%% style sheet of another site. So nobody learns anything there, and the walk names it as it is.
twice_site(What, Url, Place) ->
    Host = twice_host(Url),
    [{site, Place, What, Url} || Host =/= none, What =:= link orelse What =:= preview orelse lists:member(Host, binary:split(own_img(), <<" ">>, [global]))].
twice_host(Url) ->
    case re:run(Url, <<"^https?://[^/?#]*">>, [caseless, {capture, first, binary}]) of
        {match, [Host]} -> re:replace(string:lowercase(Host), <<"^(https://.*):443$">>, <<"\\1">>, [{return, binary}]);
        nomatch -> none
    end.

twice_place([{class, <<"aiv-part:", Place/binary>>} | _], _) -> Place;
twice_place([_ | Rest], At) -> twice_place(Rest, At);
twice_place([], At) -> At.

twice_flat(Nodes) when is_list(Nodes) -> lists:append([twice_flat(Node) || Node <- Nodes]);
twice_flat(Node) when is_tuple(Node) -> [Node | lists:append([twice_flat(Own) || Own <- tuple_to_list(Node), is_list(Own)])];
twice_flat(_) -> [].
%% The last html.disabled and the last html.label of a list count, as in aiv/html.
twice_works(Inside) -> lists:last([<<>> | [Text || {own, <<"disabled">>, Text} <- Inside]]) =:= <<>>.
twice_words(Inside) ->
    Label = lists:last([<<>> | [Words || {label, Words} <- Inside]]),
    case string:trim(Label) of <<>> -> twice_text(Inside); _ -> Label end.
twice_text(Nodes) -> iolist_to_binary([Text || {text, Text} <- twice_flat(Nodes)]).

%% ---- What the host does with a request, and what it gives to whom

%% The answer of the service, and what stands in the store afterwards. A rule or an operation that has
%% stopped each time may never end, and every store would wait for it again. So nobody asks it any more.
twice_send(World, Person, #{kind := Kind, does := Does} = Form, Typed) ->
    case persistent_term:get({twice_never, Kind, Does}, false) of
        false ->
            Ran = twice_sure(fun() -> twice_sent(World, Person, Form, Typed) end),
            walk_stopped(Ran) andalso persistent_term:put({twice_never, Kind, Does}, true),
            Ran;
        %% The walk of the pages or another process here can know it already (walk_never in walk.hrl).
        _ -> twice_clear(), {refused, 503, {error, nil}}
    end.
%% What a request leaves behind for whoever sent it.
twice_clear() -> [put(Name, Value) || {Name, Value} <- [{twice_loaded, []}, {twice_stored, none}]].
twice_sent(World, Person, #{given := Own, intent := Intent}, Typed) ->
    twice_clear(),
    try twice_apply(World, Person, Intent(maps:merge(Own, Typed))) of
        commit -> {Name, Next} = get(twice_stored), {stored, Name, Next}
    catch
        throw:aiv_denied -> {refused, 403, {error, nil}};
        throw:aiv_rejected -> {refused, 422, {error, nil}};
        throw:{aiv_rejected, Why} -> {refused, 422, {ok, Why}};
        throw:{aiv_many, _} -> {refused, 422, {ok, <<"too_many">>}};
        throw:_ -> {refused, 409, {error, nil}};
        %% The rule or the operation has stopped. Everything else that stops here is a fault of the
        %% Kit, which ends the walk, because taken for a refusal it would hide every flow.
        error:Why when Why =:= vote_failed; Why =:= operation_failed -> {refused, 503, {error, nil}}
    end.

%% The words that whoever asked reads afterwards, and where they are then.
twice_said(World, Person, {page, _, Page}, #{value := Act}, Outcome) ->
    Ran = twice_sure(fun() -> page_run(fun() -> {ok, case Outcome of
        {stored, {_, Key}, _} -> own_done(Act, Key, Page);
        {refused, _, Why} -> own_refused(Act, Why, Page)
    end} end, walk_reader(World, Person), none) end),
    {case Outcome of {refused, Status, _} -> Status; _ -> 303 end, Ran};
%% In JSON every refusal is the same one.
twice_said(_, _, _, _, {refused, _, _}) -> refused;
twice_said(_, _, _, _, _) -> done.

twice_reads(World, Right, Name, Field) -> case twice_item(World, Right, Name) of #{Field := _} -> true; _ -> false end.

%% A record as it is before it is sealed. Every host has the function that asks this, and only one with
%% kinds of record gets here.
twice_frame(#{<<"kind">> := Tag, <<"key">> := Key, <<"version">> := V} = Bound) ->
    put(twice_bound, Bound),
    [<<>>, <<Tag/binary, 0, Key/binary>>, V + 1, <<>>].

-ifdef(AIV_KINDS).
twice_height(Kind, Field) -> #{roles := #{Field := Role}} = kind(Kind), people_height(Role).
%% Whom this field of a record is about, as the forms say it: `nobody`, the record that stands for them or
%% the one that they own. Somebody reads the field on a page, an operation gets the record, or an act changes
%% it or makes it. The last word says whether only that owner can do so.
twice_about(Kind, Field) -> #{about := #{Field := Whose}} = kind(Kind), Whose.
twice_whose(World, {Kind, _} = Name, Field, Does) ->
    case twice_about(Kind, Field) of
        nobody -> nobody;
        itself -> {stands, Name};
        owner -> {owner, Name, twice_alone(World, Name, Name, Does)};
        {above, Up} -> Own = lists:nth(Up, twice_above(World, Name)), {owner, Own, twice_alone(World, Name, Own, Does)};
        {named, By, Of} -> {stands, {Of, map_get(By, element(1, map_get(Name, World)))}}
    end.
twice_alone(_, Name, Name, makes) -> true;
twice_alone(World, {Kind, _} = Name, Own, makes) ->
    [Upper | _] = twice_above(World, Name),
    twice_no_other(World, Upper, Own, fun(Right) -> twice_item(World, Right, Upper) =/= none andalso record_grows(Kind, twice_role(World, Right, Upper)) end);
twice_alone(World, {Kind, _} = Name, Own, changes) -> twice_no_other(World, Name, Own, fun(Right) -> record_writes(Kind, twice_role(World, Right, Name)) end);
twice_alone(World, Name, Own, {reads, Field}) -> twice_no_other(World, Name, Own, fun(Right) -> twice_reads(World, Right, Name, Field) end);
twice_alone(World, Name, Own, gets) -> twice_no_other(World, Name, Own, fun(Right) -> twice_item(World, Right, Name) =/= none end).
twice_no_other(World, Name, Own, Can) -> not lists:any(Can, twice_rights(World, Name) -- [{Own, owner}]).
%% Whether every version counts for somebody with this role, also one in which they see no change.
twice_counts(_) -> false.

twice_apply(World, Person, Intent) ->
    %% The same keys each time, because the program can store a reference that comes from them.
    Seal = (seal_keys(<<>>, <<>>, [{Use, 1, <<0:256>>} || Use <- [?SEALS, ?FINDS, ?REFERS, ?WRAPS]]))#{twice => true},
    Asked = case Intent of
        {operation, Kind, Op, Key, Id, _, Input} ->
            {operation, Kind, Op, Key, Id, twice_version(World, Person, Kind, Key), Input};
        {Action, Kind, Key, Id, _, Value} when Action =:= change; Action =:= write ->
            {Action, Kind, Key, Id, twice_version(World, Person, Kind, Key), Value};
        _ -> Intent
    end,
    {_, commit} = people_apply(Asked, <<"walk">>, <<"walk">>, {postgres, {twice, World, Person}, {<<>>, Seal}}),
    commit.

%% The world has one stored version. A declared end can already have
%% advanced the version that this particular person sees.
twice_version(World, Person, Kind, Key) ->
    case kind(Kind) of
        #{deadline := none} -> 1;
        _ -> case walk_record(World, Person, Kind, Key) of
            [Record] -> people_version(Record);
            [] -> 1
        end
    end.

%% The answers of the database. A record comes with the role of this person on it.
twice_load(World, Person, Wanted) ->
    length(Wanted) =< ?PEOPLE_GIVEN orelse throw({aiv_many, length(Wanted)}),
    put(twice_loaded, get(twice_loaded) ++ Wanted),
    {#{name => <<"walk">>, person => <<1:128>>, refers => <<1:128>>, opens => none, sealed => <<>>, token => <<>>, now => walk_time()},
     #{Name => Record#{grant := {<<>>, <<>>}, shown => people_shown(kind(Kind), map_get(value, Record))}
       || {Kind, Key} = Name <- Wanted, Record <- walk_record(World, Person, Kind, Key)}}.
twice_store(World, #{name := Kind} = K) ->
    #{<<"key">> := Key, <<"value">> := Next} = get(twice_bound),
    case walk_nameless(World, K, Key, Next) of
        true -> put(twice_stored, {{Kind, Key}, Next}), 1;
        false -> 3
    end.

%% The right that gives this person their role on this record: one on it, or on one around it.
twice_right(World, Person, Name) ->
    case [{Own, Role} || {Kind, _} = Own <- [Name | twice_above(World, Name)], #{Own := {_, Whose}} <- [World], Role <- [walk_role(kind(Kind), Whose, Person)], Role =/= denied] of
        [Right | _] -> Right;
        [] -> none
    end.

%% Each single right that somebody can have and that reaches this record: none, one on the record
%% itself, and one on each record around it. Only those that the forms allow.
twice_rights(World, Name) ->
    [none | [{Own, Role} || {Kind, _} = Own <- [Name | twice_above(World, Name)], Role <- twice_roles(kind(Kind))]].

twice_roles(#{share := Share, owned := Owned, within := Within, reads := Least}) ->
    [Role || Share =/= none, Role <- [member, editor], people_height(Role) >= people_height(Least)] ++ [owner || Owned > 0 orelse Within =:= none].

twice_above(World, {Kind, _} = Name) ->
    case {walk_within(Kind), World} of
        {{Field, Above}, #{Name := {Value, _}}} -> Upper = {Above, map_get(Field, Value)}, [Upper | twice_above(World, Upper)];
        _ -> []
    end.

twice_role(_, none, _) -> denied;
twice_role(_, {Name, Role}, Name) -> Role;
twice_role(World, {Upper, Role}, Name) ->
    case lists:member(Upper, twice_above(World, Name)) of true when Role =:= owner -> editor; true -> Role; false -> denied end;
%% Somebody who walks has the role that the walk gives them on each record.
twice_role(World, Person, {Kind, Key}) -> case walk_record(World, Person, Kind, Key) of [#{role := Role}] -> Role; [] -> denied end.

%% What the host gives somebody with this right of a record.
twice_item(World, Right, {Kind, Key} = Name) ->
    case World of
        #{Name := {Value, _}} ->
            Role = twice_role(World, Right, Name),
            Clear = lists:all(fun({Of, _} = Upper) -> case World of #{Upper := {Around, _}} -> people_shown(kind(Of), Around); _ -> false end end, twice_above(World, Name)),
            Record = people_effective(kind(Kind), #{kind => Kind, key => Key, version => 1, value => Value,
                seen => [1, 1, 1, 1], clear => Clear, role => Role, now => walk_time()}),
            case people_reads(Record) of true -> people_fields(Kind, Role, maps:get(value, Record)); false -> none end;
        _ -> none
    end.

%% Whether one of these fields opens this record to everybody, as public.when says.
twice_published(World, {Kind, _} = Name, Fields) ->
    #{says := When} = Own = kind(Kind),
    #{Name := {Value, _}} = World,
    lists:any(fun(Field) -> is_map_key(Field, When) end, Fields) andalso people_shown(Own, Value).

%% What a person can ask about a record: the whole value back, with every field that they like, or
%% an operation.
twice_requests(World, Person, {Kind, Key} = Name) ->
    #{operated := Operated, shape := {record, _, _, Fields}} = kind(Kind),
    Item = twice_item(World, Person, Name),
    Sends = fun(Run, Shapes, Given, Intent) -> #{place => <<>>, nth => Run, act => Run, does => Run, kind => Kind, about => Name, label => <<>>, open => Shapes, given => Given, intent => Intent} end,
    [Sends(<<"main">>, Fields, Item, fun(Given) -> {write, Kind, Key, <<"twice">>, 1, Given} end) || Item =/= none, not Operated]
        ++ [Sends(Run, Open, #{Field => hd(walk_values(Shape)) || {Field, Shape} <- Open}, fun(Given) -> {operation, Kind, Run, Key, <<"twice">>, 1, twice_input(Given)} end)
            || Item =/= none, {Of, Run, _} <- twice_runs(), Of =:= Kind, Run =/= <<"main">>, Run =/= <<"create">>,
               {Sent, _, _} <- [kind_ask(Kind, Run)], Open <- [case Sent of none -> []; {record, _, _, All} -> All end]]
        ++ [Sends(<<"create">>, Open, #{Field => case Shape of {key, Kind} -> Key; _ -> hd(walk_values(Shape)) end || {Field, Shape} <- Open}, fun(Given) -> {create, Kind, <<"twice">>, {input, twice_input(Given)}} end)
            || {{record, _, _, Open}, _, _} <- [kind_ask(Kind, <<"create">>)]].
-else.
twice_apply(_, _, {create, Kind, Id, {value, Value}}) ->
    ok = gate_vote(#{<<"id">> => Id, <<"key">> => Id, <<"version">> => 0, <<"value">> => Value}, #{}),
    put(twice_stored, {{Kind, Id}, Value}),
    commit;
twice_apply(World, Person, Intent) ->
    {Kind, Key, V, Next} = case Intent of
        {write, Own, At, _, Version, Value} -> {Own, At, Version, fun(_) -> Value end};
        {change, Own, At, _, Version, Fields} -> {Own, At, Version, fun(Old) -> maps:merge(Old, Fields) end}
    end,
    {Old, _} = map_get({Kind, Key}, World),
    put(twice_loaded, [{Kind, Key}]),
    Command = #{<<"id">> => <<"twice">>, <<"key">> => Key, <<"version">> => V},
    Mine = #{<<"actor">> => <<"walk">>, <<"id">> => <<"walk">>},
    Whole = Command#{<<"value">> => Next(Old)},
    Role = twice_role(World, Person, {Kind, Key}),
    gate_require(Role =/= denied),
    %% The ledger has no key, so the host stops where it would store the record.
    Live = #ledger{rows = #{Key => {1, Old}}},
    try case Intent of
        {write, _, _, _, _, _} -> gate_write(Role, Whole, maps:merge(Whole, Mine), Live);
        {change, _, _, _, _, Own2} -> gate_change(Role, Command, Own2, Mine, Live)
    end catch error:Why:Stack ->
        lists:keymember(persist, 2, Stack) orelse erlang:raise(error, Why, Stack),
        put(twice_stored, {{Kind, Key}, Next(Old)}),
        commit
    end.

twice_right(_, Person, Name) -> case Person of nobody -> none; _ -> {Name, Person} end.
twice_rights(_, Name) -> [none | [{Name, Role} || Role <- walk_people(), Role =/= nobody]].
twice_above(_, _) -> [].
twice_role(_, none, _) -> denied;
twice_role(_, {Name, Role}, Name) -> Role;
twice_role(_, {_, _}, _) -> denied;
twice_role(World, Person, Name) -> case World of #{Name := {_, mine}} when Person =/= nobody -> Person; _ -> denied end.
twice_item(World, Right, {_, Key} = Name) ->
    case World of
        #{Name := {Value, _}} -> try gate_seen(Key, twice_role(World, Right, Name), fun() -> {1, Value, [1, 1, 1, 1]} end) of {#{<<"value">> := Own}, read} -> Own catch throw:_ -> none end;
        _ -> none
    end.
twice_requests(World, Person, {Kind, Key} = Name) ->
    {record, _, _, Fields} = own_shape(Kind),
    [#{place => <<>>, nth => <<"main">>, act => <<"main">>, does => <<"main">>, kind => Kind, about => Name, label => <<>>, open => Fields, given => Item,
       intent => fun(Given) -> {write, Kind, Key, <<"twice">>, 1, Given} end} || Item <- [twice_item(World, Person, Name)], Item =/= none].
people_height(Role) -> maps:get(Role, #{denied => 0, public => 0, member => 1, editor => 2, owner => 3}).
%% Whether one of these fields opens this record to everybody, as publish.field says.
twice_published(World, Name, Fields) ->
    {_, Own, _, _} = gate_policy(),
    #{Name := {Value, _}} = World,
    lists:member(Own, Fields) andalso gate_shows(Value).
%% Nobody erases a person who stands in a file.
twice_about(_, _) -> nobody.
twice_whose(_, _, _, _) -> nobody.
twice_height(_, Field) -> {_, _, _, Roles} = gate_policy(), people_height(maps:get(Field, Roles, owner)).
twice_counts(Role) -> {_, Field, _, _} = gate_policy(), not gate_counting() orelse Role =:= editor andalso Field =/= <<>>.
-endif.

%% ---- The stores that differ

%% Of each kind the first two records and the last one, for a view that takes one of a list.
twice_some(Names) ->
    lists:append([lists:uniq(lists:sublist(Own, 2) ++ [lists:last(Own)]) || Kind <- lists:uniq([Kind || {Kind, _} <- Names]),
                  Own <- [lists:uniq([Name || {Of, _} = Name <- Names, Of =:= Kind])]]).

twice_sources(World, Person, Names, Words, #{forms := Forms} = First, Do, From) ->
    Typing = #{{Place, Nth} => twice_types(World, Person, Form, Words) || #{place := Place, nth := Nth} = Form <- Forms},
    twice_merge([{lists:append([twice_typed(World, Person, Form, Words, From) || Form <- Forms]), #{}}
                 | [twice_record(World, Person, Name, Words, Typing, First, Do, From) || Name <- Names, is_map_key(Name, World)]]).

twice_merge(All) -> {lists:append([Flows || {Flows, _} <- All]), twice_add([Runs || {_, Runs} <- All])}.
twice_add(All) -> lists:foldl(fun(One, Sum) -> maps:merge_with(fun(_, A, B) -> A + B end, One, Sum) end, #{}, All).

%% What everybody may read is no secret, and counts only if it is about somebody. Of the others, everything
%% that one kind of reader may not read changes at once first. Only where an answer is another one then, the
%% fields change one by one. So the work grows with the fields and not with their square.
twice_record(World, Person, {Kind, _} = Name, Words, Typing, First, Do, From) ->
    {Value, Whose} = map_get(Name, World),
    All = [{Field, Others} || {Field, Shape} <- twice_fields(Kind), not twice_gone(Kind, Value, Field),
                              twice_about(Kind, Field) =/= nobody orelse not twice_reads(World, none, Name, Field), Others <- [twice_others(Kind, Value, Field, Shape, Words)], Others =/= []],
    {Open, Secret} = lists:partition(fun({Field, _}) -> twice_reads(World, none, Name, Field) end, All),
    Told = fun(Field, What) -> What =:= keeps orelse not lists:keymember(Field, 1, Open) end,
    %% Somebody without a role on it, a member and an editor. With a field that everybody reads among them no
    %% reader would learn anything, so those are a set of their own.
    Sets = lists:usort([[Field || {Field, _} <- Open] | [[Field || {Field, _} <- Secret, Height =:= 0 orelse twice_height(Kind, Field) > Height] || Height <- [0, 1, 2]]]) -- [[]],
    {Looks, Counts} = lists:unzip([case length(Set) =< ?TWICE_ALONE of
        true -> {{Set, all}, #{}};
        false ->
            %% Each value of each field stands in one of these stores, so there are as many as the
            %% longest list of values has. A state changes alone: a draft that is published with
            %% every other change would leave no store for a stranger, and a task that is done none
            %% for a button.
            {States, Several} = lists:partition(fun({Field, _}) -> walk_picks(proplists:get_value(Field, twice_fields(Kind))) end,
                                                [One || {Field, _} = One <- All, lists:member(Field, Set)]),
            Mixed = [[{Field, lists:nth((At - 1) rem length(Others) + 1, Others)} || {Field, Others} <- Several]
                     || At <- lists:seq(1, lists:max([0 | [length(Others) || {_, Others} <- Several]]))],
            Stores = [World | [twice_mixed(World, Name, Values) || Values <- Mixed ++ [twice_unlike(Kind, Several)]]]
                ++ [World#{Name := {Value#{Field := Other}, Whose}} || {Field, Others} <- States, Other <- Others],
            {Found, Count} = twice_compare(Stores, Person, Name, Set, [], Typing, First, Do, From, all, true),
            {{Set, lists:usort([Pick || {Pick, #{what := What}} <- Found, Told(hd(Set), What)])}, Count}
    end || Set <- Sets]),
    twice_merge([{[], twice_add(Counts)} | [begin
        {Found, Runs} = twice_compare([World | [World#{Name := {Value#{Field := Other}, Whose}} || Other <- Others]], Person, Name, [Field], [map_get(Field, Value) | Others], Typing, First, Do, From, Picks, false),
        {[Flow || {_, #{what := What} = Flow} <- Found, Told(Field, What)], Runs}
    end || {Field, Others} <- All, Picks <- [twice_picks(Field, Looks)], Picks =/= []]]).

%% When somebody is erased, a field about them says nothing, whatever the rule wants (walk_erased). It
%% never had that as a value, so nobody learns one from it. The records that the rule accepts show the rest.
twice_gone(Kind, Value, Field) ->
    map_get(Field, Value) =:= null andalso lists:member(Field, lists:append(walk_going(Kind)))
        andalso not walk_accepts(Kind, Value, none) andalso twice_way(Kind, Value) =:= none.

twice_picks(Field, Looks) ->
    Own = [Picks || {Set, Picks} <- Looks, lists:member(Field, Set)],
    case lists:member(all, Own) of true -> all; false -> lists:usort(lists:append(Own)) end.

%% One store in which these fields have these values, as far as the rule accepts them together.
twice_mixed(World, {Kind, _} = Name, Values) ->
    {Value, Whose} = map_get(Name, World),
    Way = twice_way(Kind, Value),
    Next = lists:foldl(fun({Field, Other}, Now) ->
        New = Now#{Field := Other},
        case twice_stands(Kind, New, Value, Way) of true -> New; false -> Now end
    end, Value, Values),
    World#{Name := {Next, Whose}}.

%% Values of which no two are the same. If an act copies one of these fields into another one that says the
%% same already, nobody sees it.
twice_unlike(Kind, Several) ->
    lists:append([[{Field, Value} || Value <- [lists:nth(At rem length(Others) + 1, Others) | twice_numbered(proplists:get_value(Field, twice_fields(Kind)), At)]]
                  || {At, {Field, Others}} <- lists:enumerate(Several)]).
twice_numbered(string, At) -> [<<"word-", (integer_to_binary(At))/binary>>];
twice_numbered(int, At) -> [1000 + At];
twice_numbered({nullable, Shape}, At) -> twice_numbered(Shape, At);
twice_numbered({list, Shape}, At) -> [[One] || One <- twice_numbered(Shape, At)];
twice_numbered(_, _) -> [].

%% What somebody learns about these fields, each time with the page or the act that says it. Raw
%% says that every other answer counts, also one that tells nobody much.
twice_compare(Stores, Person, {Kind, _} = Name, Fields, Values, Typing, First, Do, From, Picks, Raw) ->
    Takes = fun(Pick) -> Picks =:= all orelse lists:member(Pick, Picks) end,
    Own = fun(Store, Field) -> map_get(Field, element(1, map_get(Name, Store))) end,
    [_ | Others] = Stores,
    Moves = fun(Store) -> fun(Page) -> case walk_text_key(Kind) of
        none -> Page;
        Field when is_tuple(Page) -> list_to_tuple([case One =:= Own(hd(Stores), Field) of true -> Own(Store, Field); false -> One end || One <- tuple_to_list(Page)]);
        _ -> Page
    end end end,
    Pages = twice_chosen(twice_same([First | [Do(Store, Moves(Store)) || Store <- Others]], Name)),
    Knows = lists:any(fun(Store) -> lists:any(fun(Field) -> twice_reads(Store, Person, Name, Field) end, Fields) end, Stores),
    Source = #{name => Name, field => hd(Fields), fields => Fields, values => Values, from => From, typed => #{}, to => none, run => make_ref()},
    Blind = twice_blind(Stores, Person, Name, Fields),
    Unread = twice_only(Blind, Pages),
    Page = [{page, Source#{by => page, who => Person, what => differs, values => twice_only(Blind, Values), seen => Seen}}
            || Takes(page), Seen <- [[map_get(what, One) || One <- Unread]], twice_differ(Seen)]
        ++ [{page, Source#{by => Form, who => Person, what => shows, values => twice_only(Blind, Values), seen => Seen}}
            || Takes(page), #{place := Place, nth := Nth} = Form <- twice_asks(Unread), not is_map_key(choice, Form),
               Seen <- [[length([N || #{place := At, nth := N} <- map_get(forms, One), At =:= Place, N =:= Nth]) || One <- Unread]], twice_differ(Seen)],
    %% What a page asks of one other site, all of it together.
    Sites = [{sites, Source#{by => {site, Place}, who => {site, Host}, what => What, seen => Seen}}
             || Takes(sites), {What, Host} <- lists:usort([{What, twice_host(Url)} || #{sites := All} <- Pages, {What, Url, _} <- All]),
                Asked <- [[[{Url, Place} || {Of, Url, Place} <- map_get(sites, One), Of =:= What, twice_host(Url) =:= Host] || One <- Pages]],
                Seen <- [[[Url || {Url, _} <- One] || One <- Asked]], twice_differ(Seen),
                Place <- [hd([Place || One <- Asked, {Url, Place} <- One, not lists:all(fun(Other) -> lists:member(Url, Other) end, Seen)] ++ [<<>>])]],
    {Acts, Runs} = lists:unzip([begin
        {Flows, Count} = twice_act(Stores, Person, Knows, Blind, Source, Pages, Form, Typed, Raw),
        {[{{Place, Nth, Whole}, Flow} || Flow <- Flows], Count}
    end || #{place := Place, nth := Nth} = Form <- twice_asks(Pages), Whole <- maps:get({Place, Nth}, Typing, [#{}]), Takes({Place, Nth, Whole}),
           %% Somebody who changes a field that they may read types no value that stands there already.
           Typed <- [maps:filter(fun(Field, Given) -> not (Knows andalso map_get(about, Form) =:= Name andalso lists:member(Field, Fields)
               andalso lists:any(fun(Store) -> Own(Store, Field) =:= Given end, Stores)) end, Whole)], Whole =:= #{} orelse Typed =/= #{}]),
    {lists:append([Page, Sites | Acts]), twice_add([#{{Kind, hd(Fields), element(2, From)} => length(Others)} | Runs])}.

twice_differ(Seen) -> length(lists:usort(Seen)) > 1.

%% In which of these stores a reader may read none of these fields. A draft that one of them
%% publishes is open there and nowhere else, so only that store does not count for a stranger. A form
%% can publish by a field that strangers may not read. That they see such a record tells them what the
%% field says, and the form wants that. So for them either the stores count in which the record is
%% published or the others, whichever are more: what differs among those is told by nothing in a form.
twice_blind(Stores, Right, Name, Fields) ->
    All = [{not lists:any(fun(Field) -> twice_reads(Store, Right, Name, Field) end, Fields),
            twice_role(Store, Right, Name) =:= denied andalso twice_published(Store, Name, Fields)} || Store <- Stores],
    Most = length([x || {true, true} <- All]) > length([x || {true, false} <- All]),
    [Blind andalso Published =:= Most || {Blind, Published} <- All].
twice_only(_, []) -> [];
twice_only(Blind, All) -> [One || {true, One} <- lists:zip(Blind, All)].

%% Each form that some of these pages offer.
twice_asks(Pages) -> maps:values(maps:from_list([{{Place, Nth}, Form} || #{forms := Forms} <- lists:reverse(Pages), #{place := Place, nth := Nth} = Form <- Forms])).

%% The other values that a field can have in this record. The rule has to accept each of them.
twice_others(Kind, Value, Field, Shape, {Texts, Numbers}) ->
    {record, _, _, Fields} = own_shape(Kind),
    Way = twice_way(Kind, Value),
    Near = [Text || {Name, string} <- Fields, Name =/= Field, Text <- [map_get(Name, Value)], Text =/= <<>>],
    {Certain, More} = twice_values(Shape, Texts, Numbers, Near),
    All = [Other || Other <- lists:uniq(Certain ++ More), Other =/= map_get(Field, Value), twice_stands(Kind, Value#{Field := Other}, Value, Way)],
    lists:sublist(All, max(?TWICE_VALUES, length([Other || Other <- Certain, lists:member(Other, All)]))).

%% First what the program compares, with what is near it, and then what is far from all of that.
twice_values(string, Texts, _, Near) -> {[<<"card-4111-1111">>, <<>> | Texts], Near ++ [<<"other">>, <<"word">>]};
twice_values(int, _, Numbers, _) -> {[7, 0 | [N + D || N <- Numbers, D <- [0, 1, -1]]], [1, 2, 1000000]};
twice_values({nullable, Shape}, Texts, Numbers, Near) ->
    {Certain, More} = twice_values(Shape, Texts, Numbers, Near), {[null | Certain], More};
twice_values({list, _} = Shape, _, _, _) -> {[], walk_values(Shape)};
twice_values(Shape, _, _, _) -> {walk_values(Shape), []}.

%% Whether a record can say this: as a new one, as a change of the record that is there, or after
%% the change of one field by which that one came about, as from open to done.
twice_stands(Kind, Value, Now, Way) ->
    walk_accepts(Kind, Value, none) orelse walk_accepts(Kind, Value, Now) orelse Way =/= none andalso
        begin Before = maps:merge(Value, Way), walk_accepts(Kind, Before, none) andalso walk_accepts(Kind, Value, Before) end.
twice_way(Kind, Value) ->
    {record, _, _, Fields} = own_shape(Kind),
    Ways = [#{Name => Other} || {Name, Shape} <- Fields, Other <- walk_few(Shape), Other =/= map_get(Name, Value)],
    case walk_accepts(Kind, Value, none) orelse lists:search(fun(Way) -> Before = maps:merge(Value, Way), walk_accepts(Kind, Before, none) andalso walk_accepts(Kind, Value, Before) end, Ways) of {value, Way} -> Way; _ -> none end.

%% What a person types: the form as it stands, then in every field a value that some of the stores
%% have in every field too, as somebody who guesses, and of each field the values that change the
%% answer of the service. Any other text would be stored as it is, and nobody learns from that.
twice_types(World, Person, #{open := Open} = Form, {Texts, _}) ->
    Says = fun(Typed) -> case twice_send(World, Person, Form, Typed) of {stored, _, _} -> stored; Other -> Other end end,
    Plain = Says(#{}),
    Guess = #{Name => case Shape of string -> <<"card-4111-1111">>; int -> 7 end || {Name, Shape} <- Open, Shape =:= string orelse Shape =:= int},
    Guesses = case map_size(Guess) =:= 0 orelse Says(Guess) of true -> []; stored -> [Guess]; _ -> [#{Name => Value} || Name := Value <- Guess] end,
    Others = lists:append([begin
        All = [{Says(Typed), Typed} || Value <- lists:uniq(walk_few(Shape) ++ [Text || Shape =:= string, Text <- Texts]), Typed <- [#{Name => Value}]],
        [Typed || {_, Typed} <- lists:ukeysort(1, [One || {Answer, _} = One <- All, Answer =/= Plain])]
    end || {Name, Shape} <- Open]),
    lists:uniq([#{} | Guesses ++ Others]).

%% ---- What each reader sees of an act

twice_act(Stores, Person, Knows, Blind, #{name := Name, fields := Fields, values := Values, from := From} = Source, Pages, #{place := Place, nth := Nth, act := Act} = Asked, Typed, Raw) ->
    Forms = [case [Own || #{place := At, nth := N} = Own <- map_get(forms, One), At =:= Place, N =:= Nth] of [Own] -> Own; [] -> none end || One <- Pages],
    Done = [case Own of none -> none; _ -> twice_send(Store, Person, Own, Typed) end || {Store, Own} <- lists:zip(Stores, Forms)],
    After = [case One of {stored, Which, Next} -> Store#{Which => {Next, mine}}; _ -> Store end || {Store, One} <- lists:zip(Stores, Done)],
    Written = lists:usort([Which || {stored, Which, _} <- Done]),
    Flow = Source#{by => Asked, typed => Typed, run => make_ref()},
    Same = not twice_differ([map_get(about, Own) || Own <- Forms, Own =/= none]),
    %% Whoever presses a button that carries something of the field has read it.
    Carried = twice_differ([map_get(given, Own) || Own <- Forms, Own =/= none]),
    Answers = [Flow#{who => Person, what => answer, values => twice_only(Blind, Values), seen => Seen}
               || lists:member(true, Blind), Seen <- [[case Own of none -> none; _ -> twice_said(Store, Person, From, Own, One) end || {Store, Own, One} <- twice_only(Blind, lists:zip3(After, Forms, Done))]],
                  twice_differ([One || One <- Seen, One =/= none])],
    %% The stores were different in this field. Somebody who may not read it has made them equal,
    %% and no operation of the program did it.
    Replaced = [Flow#{who => Person, what => replaces, seen => [map_get(Field, Next) || {stored, _, Next} <- Done]}
                || not Knows, Act =:= <<"main">>, Written =:= [Name], length([x || {stored, _, _} <- Done]) =:= length(Done), Field <- Fields,
                   not twice_differ([map_get(Field, Next) || {stored, _, Next} <- Done])],
    %% Whoever asked and may read the field learns nothing from what is theirs.
    Mine = [Which || Knows, Which <- Written, Store <- After, not is_map_key(Which, hd(Stores)) orelse twice_role(Store, Person, Which) =:= owner],
    Learns = [Flow#{who => Right, what => What, values => twice_only(Shut, Values), seen => Seen, to => To}
              || Right <- lists:uniq([Right || Which <- Written, Store <- After, is_map_key(Which, Store), Right <- twice_rights(Store, Which)]),
                 not lists:any(fun(Which) -> Right =:= {Which, owner} end, Mine),
                 Shut <- [[A andalso B || {A, B} <- lists:zip(twice_blind(Stores, Right, Name, Fields), twice_blind(After, Right, Name, Fields))]],
                 {What, Seen, To} <- twice_seen(Right, Name, twice_only(Shut, lists:zip3(Done, Stores, After)), Same, Raw),
                 %% Not every list has as many choices.
                 What =/= offers orelse not is_map_key(choice, Asked)],
    {Answers ++ Replaced ++ Learns ++ twice_copies(Name, Fields, Flow, Carried, lists:zip3(Done, Stores, After)), #{{element(1, Name), hd(Fields), {act, Place, Nth}} => length(Stores) - 1, {stored, map_get(kind, Asked), Act} => length(Written)}}.

%% The records that changed, as somebody with this right reads them in each store. The number that they
%% get with a record moves only if they see something of the change (gate_counted). So a change of
%% something else says nothing to them, unless every version counts for them.
twice_seen(Right, {Kind, _} = Name, All, Same, Raw) ->
    Done = [One || {One, _, _} <- All],
    Written = lists:usort([Which || {stored, Which, _} <- Done]),
    Moved = fun(Before, Which, Item) -> Item =/= twice_item(Before, Right, Which) orelse twice_counts(twice_role(Before, Right, Which)) end,
    Reads = [[{Which, Item, Item =/= none andalso One =/= none andalso element(1, One) =:= stored andalso element(2, One) =:= Which andalso Moved(Before, Which, Item)}
              || Which <- Written, Item <- [twice_item(Store, Right, Which)]] || {One, Before, Store} <- All],
    Stored = [Which || {stored, Which, _} <- Done],
    To = case Written of [] -> none; [Name] -> same; [{Kind, _}] -> another; [{Other, _} | _] -> Other end,
    case twice_differ(Reads) andalso lists:usort(Stored) of
        false -> [];
        [Which] when Same ->
            Items = [Item || {Row, {stored, _, _}} <- lists:zip(Reads, Done), {Own, Item, _} <- Row, Own =:= Which, is_map(Item)],
            Fields = lists:usort([Field || Item <- Items, Field := Value <- Item, lists:any(fun(Other) -> maps:get(Field, Other, none) =/= Value end, Items)]),
            What = if Fields =/= [] -> {writes, Fields}; true -> case lists:member(none, Done) of true -> offers; false -> whether end end,
            Shown = fun({stored, _, _}, [{_, Item, _}]) when Fields =/= [], is_map(Item) -> maps:with(Fields, Item); ({stored, _, _}, [{_, none, _}]) -> hidden; ({stored, _, _}, _) -> stored; (none, _) -> none; (_, _) -> refused end,
            %% Nobody hears of a request of somebody else that was refused, or of a record that they
            %% do not get. So what they see says something only if they see it for half of the values
            %% or for fewer.
            Sees = length([x || [{_, _, true}] <- Reads]),
            [{What, [Shown(One, Row) || {One, Row} <- lists:zip(Done, Reads)], To} || Raw orelse Fields =/= [] orelse Sees > 0 andalso 2 * Sees =< length(Done)];
        _ -> [{which, [case One of {stored, {_, Key}, _} -> {changes, Key}; _ -> none end || One <- Done], element(1, hd(Written))}]
    end.

%% ---- What an erasure leaves

%% Two fields are about one person if the same record says who that is, or if nobody but the owner of both
%% could do this act. Somebody who may read a bill of others can copy it into a diary of their own, although
%% whoever walks owns both.
twice_one_person({owner, Own, _}, {owner, Own, _}) -> true;
twice_one_person({owner, _, true}, {owner, _, true}) -> true;
twice_one_person(One, Other) -> One =:= Other.

%% The fields into which this act has written something that follows from these ones, and that are not about
%% the same person. Each store has another value there. Where several fields are other ones at once, each has
%% another value by itself, and what an act leaves as it was in its store is no copy.
twice_copies(Name, Fields, Flow, Carried, All) ->
    How = fun(Which) -> case element(2, hd(All)) of #{Which := _} -> changes; _ -> makes end end,
    Wrote = fun(Which, Into, {Next, Store, _}) -> case Store of #{Which := {#{Into := Same}, _}} -> map_get(Into, Next) =/= Same; _ -> true end end,
    [Flow#{what => keeps, who => {element(1, Which), Into}, to => case Which of Name -> same; _ -> another end, seen => [case One of {stored, Which, #{Into := Copy}} -> #{Into => Copy}; _ -> none end || {One, _, _} <- All]}
     || Which <- lists:usort([Which || {{stored, Which, _}, _, _} <- All]), Own <- [[{Next, Store, After} || {{stored, Of, Next}, Store, After} <- All, Of =:= Which]],
        Into <- [Field || Field := _ <- element(1, hd(Own)), twice_differ([map_get(Field, Next) || {Next, _, _} <- Own]), lists:any(fun(One) -> Wrote(Which, Field, One) end, Own)],
        lists:any(fun(Field) ->
            Whose = twice_whose(element(2, hd(All)), Name, Field, case Carried of true -> {reads, Field}; false -> gets end),
            Whose =/= nobody andalso lists:any(fun({_, _, After}) -> not twice_one_person(Whose, twice_whose(After, Which, Into, How(Which))) end, Own)
        end, Fields)].

%% Two words, typed one after the other into an operation. If both the field of a person and another one have
%% something else then, the other one keeps what was typed. The field of the person is the one with the name
%% of the input, if there is one.
twice_typed(World, Person, #{open := Open, does := Does} = Form, {Texts, _}, From) ->
    [#{name => Which, field => Field, fields => [Field], values => Values, typed => #{}, from => From, by => Form, what => keeps, who => {element(1, Which), Into},
       seen => [#{Into => map_get(Into, Next)} || Next <- [First, Second]], to => typed, run => make_ref()}
     || Does =/= <<"main">>, {Name, Shape} <- Open, {Values, Which, First, Second} <- twice_pair(World, Person, Form, Name, twice_two(Shape, Texts)),
        {How, After} <- [{case World of #{Which := _} -> changes; _ -> makes end, World#{Which => {First, mine}}}],
        Moved <- [#{Field => twice_whose(After, Which, Field, How) || Field := One <- First, One =/= map_get(Field, Second)}],
        Field := Whose <- case Moved of #{Name := Own} when Own =/= nobody -> #{Name => Own}; _ -> Moved end, Whose =/= nobody,
        Into := Other <- Moved, not twice_one_person(Whose, Other)].

%% The first two of which the service stores both, and what it stores then.
twice_pair(_, _, _, _, []) -> [];
twice_pair(World, Person, Form, Name, [[One, Two] | Rest]) ->
    Send = fun(Value) -> twice_send(World, Person, Form, #{Name => Value}) end,
    case Send(One) of
        {stored, Which, First} ->
            case Send(Two) of {stored, Which, Second} -> [{[One, Two], Which, First, Second}]; _ -> twice_pair(World, Person, Form, Name, Rest) end;
        _ -> twice_pair(World, Person, Form, Name, Rest)
    end.

%% Nobody compares these two. An operation can refuse them, as one that wants an address with an @, so then the
%% same come with each text that the program compares behind them.
twice_two(string, Texts) -> [[<<"word", Text/binary>>, <<"other", Text/binary>>] || Text <- [<<>> | Texts]];
twice_two(int, _) -> [[2, 3]];
twice_two({nullable, Shape}, Texts) -> twice_two(Shape, Texts);
twice_two({list, Shape}, Texts) -> [[[One], [Two]] || [One, Two] <- twice_two(Shape, Texts)];
twice_two({record, _, _, Fields}, Texts) ->
    Plain = #{Name => hd(walk_values(Shape)) || {Name, Shape} <- Fields},
    lists:sublist([[Plain#{Name := One}, Plain#{Name := Two}] || {Name, Shape} <- Fields, [One, Two] <- twice_two(Shape, Texts)], 1);
twice_two(_, _) -> [].

%% One line for what goes by one deed from the fields about one person into the same fields of a record, if
%% that is the value. Whether there was something is a yes or no that is left of nearly everything.
twice_keeps(Flows) ->
    Each = maps:groups_from_list(fun(#{name := {Kind, _}, field := Field, who := {Of, Into}, to := To} = Flow) ->
        {{Kind, Of, To, twice_by(keeps, Flow), twice_about(Kind, Field)}, Into, Field}
    end, Flows),
    Kept = [{Way, Into, Field, Own} || {{_, _, To, _, _} = Way, Into, Field} := Own <- Each, To =:= typed orelse not twice_bit([twice_part(Flow) || Flow <- Own])],
    Fields = maps:groups_from_list(fun({Way, Into, _, _}) -> {Way, Into} end, fun({_, _, Field, _}) -> Field end, Kept),
    Lines = maps:groups_from_list(fun({Way, Into, _, _}) -> {Way, lists:sort(map_get({Way, Into}, Fields))} end, Kept),
    [twice_kept(Way, Names, lists:usort([Into || {_, Into, _, _} <- All]), lists:append([Own || {_, _, _, Own} <- All])) || {{Way, Names}, All} <- lists:sort(maps:to_list(Lines))].

twice_kept({Kind, Of, To, By, Whose}, Fields, Intos, Flows) ->
    Typed = To =:= typed,
    {It, Are} = case Fields of [_] -> {"it", "is"}; _ -> {"them", "are"} end,
    Deed = twice_named(By),
    Person = case Whose of
        owner -> "its owner";
        itself -> "the person for whom it stands";
        {named, Field, _} -> ["the person for whom its ", Field, " stands"];
        {above, Up} -> ["the owner of the ", lists:nth(Up, twice_around(Kind)), " around it"]
    end,
    {Example, With} = twice_example(Flows, keeps, By),
    #{rule => keeps, much => <<"the value">>, kind => Kind, fields => Fields, by => twice_doer(By),
      who => [<<Of/binary, ".", Into/binary, " after an erasure">> || Into <- Intos],
      pages => lists:usort([begin {url, Address} = 'aiv@pages':address(Own), Address end || #{from := {page, _, Own}} <- Flows]),
      place => case By of {deed, Own, Does} -> twice_function(Own, Does); _ -> element(tuple_size(By), By) end,
      says => twice_parts(["An erasure leaves ", ["what somebody types as " || Typed], twice_and(Fields), " of ", twice_a(Kind), ", which ", Are, " about ", Person, ": ",
                           Deed, " writes ", It, " into ", twice_and(Intos), " of ", case To of another when Of =:= Kind -> ["another ", Of]; _ -> twice_a(Of) end, [" too" || Typed], "."]),
      example => twice_parts(Example), edit => twice_parts(["leave ", twice_and(Fields), " out of what ", Deed, " writes into ", twice_and(Intos)]),
      count => twice_parts([integer_to_binary(length(Flows)), case Flows of [_] -> " pair of runs"; _ -> " pairs of runs" end, " showed it", With])}.

twice_around(Kind) -> case walk_within(Kind) of {_, Above} -> [Above | twice_around(Above)]; none -> [] end.

%% ---- What is told

%% A way is one field that goes to somebody by one deed: into one field of a record, in the words
%% of an answer, or as a yes or no. The same flow comes from many pages, people and values, and is
%% one line with everybody who learns something there.
twice_ways(World, Flows) ->
    Each = maps:groups_from_list(fun({Key, _}) -> Key end, fun({_, Flow}) -> Flow end, lists:append([twice_split(Flow) || Flow <- Flows])),
    Ways = lists:keysort(1, [{{twice_rank(How), Key}, lists:usort([twice_reader(World, Flow) || Flow <- Own]), lists:usort([twice_part(Flow) || Flow <- Own]), Own} || {_, _, How, _, _} = Key := Own <- Each]),
    Joined = lists:foldl(fun twice_join/2, [], Ways),
    Told = [Way || Way <- Joined, not lists:any(fun(Other) -> twice_covers(Other, Way) end, Joined)],
    %% Fields that go the same way to the same people have one line.
    lists:sort(maps:to_list(maps:groups_from_list(fun({{Rank, {Kind, Field, How, To, By}}, Readers, Parts, [#{name := Name} | _]}) ->
        {Rank, Kind, case How of {writes, _} -> writes; _ -> How end, To, By, Readers, twice_may(World, Name, Field), twice_bit(Parts)}
    end, fun({{_, {_, Field, How, _, _}}, _, _, Own}) -> {Field, How, Own} end, Told))).

%% A value that arrives in several fields goes several ways, because not everybody reads them all.
twice_split(#{name := {Kind, _}, field := Field, what := What, seen := Seen, to := To} = Flow) ->
    Key = fun(How) -> {Kind, Field, How, To, twice_by(What, Flow)} end,
    case What of
        {writes, Into} -> [{Key({writes, One}), Flow#{seen := Own}} || One <- Into, Own <- [[case Item of #{One := Value} -> #{One => Value}; _ when is_map(Item) -> #{}; _ -> Item end || Item <- Seen]], twice_differ(Own)];
        %% Words with the value in them say more than whether the act was done.
        answer -> [{Key(case twice_bit([twice_part(Flow)]) of true -> answer; false -> words end), Flow}];
        _ -> [{Key(What), Flow}]
    end.

%% Which of the values an answer tells apart.
twice_part(#{values := Values, seen := Seen}) ->
    Kinds = lists:uniq(Seen),
    lists:zip(Values, [length(lists:takewhile(fun(Other) -> Other =/= One end, Kinds)) || One <- Seen]).
twice_bit(Parts) -> lists:all(fun(Part) -> length(lists:usort([Class || {_, Class} <- Part])) =< 2 end, Parts).

%% Whether one answer tells apart whatever the other one does, as far as both have the same values.
twice_finer(Parts, Others) -> lists:all(fun(Other) -> lists:any(fun(One) ->
    Both = lists:usort([{A, B} || {Value, B} <- Other, {_, A} <- [lists:keyfind(Value, 1, One)]]),
    length(lists:usort([B || {_, B} <- Both])) > 1 andalso length(Both) =:= length(lists:usort([A || {A, _} <- Both]))
end, Parts) end, Others).

%% One yes or no is one line, whoever hears it: the person who asked, those who see whether the
%% record changes, and those who miss a button that the service leaves out.
twice_join({{_, {Kind, Field, How, To, By}}, Readers, Parts, Flows} = Way, Done) ->
    Same = fun({{_, {Of, Own, Other, Where, Do}}, _, Known, _}) ->
        {Of, Own} =:= {Kind, Field} andalso twice_whether(How) andalso twice_whether(Other) andalso twice_decides(Do) =:= twice_decides(By)
            andalso lists:member(To, [none, Where]) andalso twice_finer(Known, Parts)
    end,
    case lists:splitwith(fun(One) -> not Same(One) end, Done) of
        {Before, [{Key, Has, Known, Own} | After]} -> Before ++ [{Key, lists:usort(Has ++ Readers), lists:usort(Known ++ Parts), Own ++ Flows} | After];
        {_, []} -> Done ++ [Way]
    end.
twice_whether(How) -> lists:member(How, [whether, answer, shows, offers]).

%% A line about a yes or no says nothing new if another line has all of its readers and tells them
%% that and more. Whoever learns only the yes or no keeps it.
twice_covers({{_, {Of, Own, Other, Where, Do}}, Has, Known, _}, {{_, {Kind, Field, How, To, By}}, Readers, Parts, _}) ->
    twice_whether(How) andalso not twice_whether(Other) andalso {Of, Own} =:= {Kind, Field}
        andalso (Do =:= By andalso Where =:= To orelse Other =:= words andalso twice_decides(Do) =:= twice_decides(By))
        andalso Readers -- Has =:= [] andalso twice_finer(Known, Parts).

twice_rank({writes, _}) -> 1;
twice_rank(How) -> maps:get(How, #{which => 2, words => 3, whether => 4, answer => 5, shows => 6, offers => 7}, 9).

%% What does it: a form that carries the value, or the rule or an operation by its name.
twice_by(What, #{by := #{act := Act, does := Does, kind := Kind, label := Label, place := Place} = Form}) ->
    case is_map_key(value, Form) andalso (What =:= which orelse What =:= offers orelse What =:= shows orelse (is_tuple(What) orelse What =:= keeps) andalso Does =:= <<"main">>) of
        true -> {form, Kind, Does, Act, Label, Place};
        false -> {deed, Kind, Does}
    end;
twice_by(_, #{by := {site, Place}, from := {_, Page, _}}) -> {page, Page, Place};
twice_by(_, #{from := {_, Page, _}}) -> {page, Page, <<>>}.
twice_decides({form, Kind, Does, _, _, _}) -> {deed, Kind, Does};
twice_decides(By) -> By.

%% Who learns it, as the forms say it: a role on the record itself, on one around it or on another
%% one. Whoever asked has the right that gives them their role.
twice_reader(_, #{who := {site, Host}}) -> {site, Host};
twice_reader(World, #{who := Who, name := Name}) ->
    case is_atom(Who) andalso Who =/= none of
        true -> case twice_right(World, Who, Name) of none when Who =:= nobody -> none; none -> signed_in; Right -> twice_where(World, Right, Name) end;
        false -> twice_where(World, Who, Name)
    end.
twice_where(_, none, _) -> none;
twice_where(_, {Name, Role}, Name) -> {same, Role};
twice_where(World, {{Kind, _} = Of, Role}, {Own, _} = Name) ->
    Above = twice_above(World, Name),
    {case lists:member(Of, Above) of true -> {the, Kind}; false -> case Kind =:= Own orelse lists:keymember(Kind, 1, Above) of true -> {another, Kind}; false -> {the, Kind} end end, Role}.

%% Everybody who may read the field, whatever state the record is in.
twice_may(World, Name, Field) -> [twice_where(World, Right, Name) || Right <- twice_rights(World, Name), Right =/= none, twice_reads(World, Right, Name, Field)].

%% ---- The sentences. A text from the program or from a record is marked, and the Kit quotes it.

twice_line({{_, Kind, How, To, By, Readers, May, Bit}, Ways}, Runs) ->
    Flows = lists:append([Own || {_, _, Own} <- Ways]),
    Fields = lists:usort([Field || {Field, _, _} <- Ways]),
    {It, Decides} = case Fields of [_] -> {"it", "it decides "}; _ -> {"them", "they decide "} end,
    Deed = twice_named(By),
    {Who, S} = twice_people(Readers, Kind),
    Changed = case To of none -> ["the ", Kind]; same -> ["the ", Kind]; another -> ["another ", Kind]; _ -> twice_a(To) end,
    Page = ["the page ", case By of {page, Name, _} -> Name; _ -> "" end],
    {Rule, Says, Edit} = case How of
        writes -> {writes, [Deed, " writes ", It, " into ", twice_and(lists:usort([Into || {_, {writes, Into}, _} <- Ways])), case To of same -> []; _ -> [" of ", Changed] end],
                   ["leave ", twice_and(Fields), " out of what ", Deed, " writes"]};
        which -> {which, [Decides, "which ", To, " ", Deed, " changes"], "choose the record by something that they may read"};
        words -> {words, [Deed, " says ", It, " in the answer to whoever asks"], "refuse with words that do not say it"};
        offers -> {offers, [Deed, " is there only for some values of ", It], "decide by something that they may read"};
        shows -> {offers, [Deed, " is there only for some values of ", It], "decide by something that they may read"};
        differs -> {differs, ["the service gives ", It, " to ", Page], "report it, because no program can do that by itself, and the service is at fault"};
        replaces -> {replaces, "the service stores what they send", "report it, because no program can do that by itself, and the service is at fault"};
        link -> {link, [Page, " puts ", It, " into a link to ", case Readers of [_] -> "that site"; _ -> "them" end], ["leave ", twice_and(Fields), " out of the address"]};
        preview -> {link, [Page, " puts ", It, " into the address of its preview, for which a program asks that shows a link to the page"], ["leave ", twice_and(Fields), " out of the address"]};
        _ when How =:= whether; How =:= answer -> {whether, [Decides, "whether ", Deed, " refuses", case {To, By} of {none, _} -> []; {same, _} -> []; {_, {deed, _, <<"create">>}} -> [" ", Changed]; _ -> [" a change of ", Changed] end],
                                                       "decide by something that they may read"};
        _ -> {site, [Page, " puts ", It, " into the address of ", case How of picture -> "a picture"; icon -> "its icon" end, ", for which a browser asks by itself"],
              ["leave ", twice_and(Fields), " out of the address, also where ", Decides, "only which one it is"]}
    end,
    %% Whoever has a role on the record itself has named it already.
    Of = case lists:keymember(same, 1, [One || {_, _} = One <- Readers]) of true -> []; false -> [" of ", twice_a(Kind)] end,
    %% A field that everybody may read in some records is a secret only in the others.
    Until = [" until everybody may see it" || lists:any(fun(Field) -> twice_height(Kind, Field) =:= 0 end, Fields)],
    {Example, With} = twice_example(Flows, How, By),
    %% Several people learn from one pair of runs, which counts once.
    Pairs = lists:sum(maps:values(maps:map(fun(_, All) -> lists:max(All) end, maps:groups_from_list(fun({Run, _}) -> Run end, fun({_, N}) -> N end,
        [{{Run, twice_spot(Flow)}, length([x || One <- tl(Seen), How =:= replaces orelse One =/= hd(Seen)])} || #{run := Run, seen := Seen} = Flow <- Flows])))),
    Tried = lists:sum([maps:get({Kind, Field, Spot}, Runs, 0) || {Field, Spot} <- lists:usort([{Field, twice_spot(Flow)} || #{field := Field} = Flow <- Flows])]),
    Much = case Bit andalso How =/= replaces andalso lists:any(fun(#{values := Values}) -> length(Values) > 2 end, Flows) of true -> <<"one yes or no">>; false -> <<"the value">> end,
    #{rule => Rule, much => Much, kind => Kind, fields => Fields, by => twice_doer(By), who => twice_learners(Readers),
      pages => lists:usort([begin {url, Address} = 'aiv@pages':address(Own), Address end || #{from := {page, _, Own}} <- Flows]),
      place => case By of {deed, Of2, Does} -> twice_function(Of2, Does); _ -> element(tuple_size(By), By) end,
      says => twice_parts([Who, case How of replaces -> [" replace", S]; _ -> [" learn", S] end, " ", twice_and(Fields), Of, ", which ", twice_only_may(May), Until, ": ", Says, "."]),
      example => twice_parts(Example), edit => twice_parts(Edit),
      count => twice_parts([integer_to_binary(Pairs), " of ", integer_to_binary(Tried), " pairs of runs showed it · ", Much, With])}.

%% Who learns it and what hands it on, as a contract has them (contracts/learns/). It holds no
%% address that a value can change, and whoever has a role is among everybody.
twice_learners([{site, Host}]) -> [Host];
twice_learners([{site, _} | _]) -> [<<"several sites">>];
twice_learners(Readers) ->
    case {lists:member(none, Readers), lists:member(signed_in, Readers)} of
        {true, _} -> [<<"everybody">>];
        {_, true} -> [<<"everybody who has signed in">>];
        _ -> [iolist_to_binary([twice_role(Role), case Where of same -> []; {the, Of} -> [" of the ", Of]; {another, Of} -> [" of another ", Of] end]) || {Where, Role} <- Readers]
    end.
twice_doer({page, Page, _}) -> <<"page.", Page/binary>>;
twice_doer({form, _, _, Act, _, _}) -> <<"act.", (map_get(Act, twice_acts()))/binary>>;
twice_doer({deed, Kind, Run}) -> twice_function(Kind, Run).

%% Where a flow was tried, as the runs are counted.
twice_spot(#{by := #{place := Place, nth := Nth}}) -> {act, Place, Nth};
twice_spot(#{from := From}) -> element(2, From).

%% These people at the start of a sentence, and the end of its verb.
twice_people([{site, Host}], _) -> {twice_foreign(Host), "s"};
twice_people([{site, Host} | _], _) -> {["Several sites, such as ", twice_foreign(Host), ","], ""};
twice_people(Readers, Kind) ->
    case {lists:member(none, Readers), lists:member(signed_in, Readers)} of
        {true, _} -> {"Everybody", "s"};
        {_, true} -> {"Everybody who has signed in", "s"};
        _ ->
            [[First | Roles] | More] = [[twice_role(Role) || Role <- Own] ++ [Where] || {Where, Own} <- twice_places(Readers)],
            Say = fun(All) -> [twice_and(lists:droplast(All)), " of ", case lists:last(All) of
                same -> twice_a(Kind);
                {the, Of} -> ["the ", Of];
                {another, Kind} -> ["another ", Kind, " without a role on this one"];
                {another, Of} -> ["another ", Of]
            end] end,
            {lists:join(", and ", [Say([[string:uppercase(binary:part(First, 0, 1)), binary:part(First, 1, byte_size(First) - 1)] | Roles]) | [Say(One) || One <- More]]) ++ ["," || More =/= []],
             case Readers of [{_, owner}] -> "s"; _ -> "" end}
    end.

twice_only_may([]) -> "nobody may read";
twice_only_may(May) -> ["only ", lists:join(", and ", [case Where of
    same -> ["its ", twice_and([case Role of owner -> <<"owner">>; _ -> twice_role(Role) end || Role <- Roles])];
    {_, Of} -> [twice_and([twice_role(Role) || Role <- Roles]), " of the ", Of]
end || {Where, Roles} <- twice_places(May)]), " may read"].

%% The roles on each of these records: the record itself, those around it and others.
twice_places(Readers) ->
    [{Where, [Role || Role <- [member, editor, owner], lists:member({Where, Role}, Readers)]}
     || Where <- lists:sort(fun(A, B) -> twice_order(A) =< twice_order(B) end, lists:uniq([Where || {Where, _} <- Readers]))].
twice_order(same) -> {0, same};
twice_order({the, Of}) -> {1, Of};
twice_order({another, Of}) -> {2, Of}.
twice_role(member) -> <<"members">>;
twice_role(editor) -> <<"editors">>;
twice_role(owner) -> <<"the owner">>.

twice_named({deed, Kind, <<"main">>}) -> ["the rule of ", Kind];
twice_named({deed, Kind, Run}) -> twice_function(Kind, Run);
twice_named({form, _, _, Act, <<>>, _}) -> ["the act ", map_get(Act, twice_acts())];
twice_named({form, _, _, _, Label, _}) -> ["the button ", twice_foreign(Label)];
twice_named(_) -> [].
twice_function(Kind, Run) -> hd([Name || {Of, Own, Name} <- twice_runs(), Of =:= Kind, Own =:= Run]).

%% Two of the values and what came of each: two answers rather than one and none, words of a page
%% rather than the two words of JSON, and then the shortest. After it stands what somebody pressed
%% and typed.
twice_example([#{field := Field, values := [A, B | _], seen := [Same | _]} | _], replaces, _) ->
    {["With ", Field, " ", twice_show(A), " and with ", twice_show(B), ": ", twice_show(Same)], []};
twice_example(Flows, _, By) ->
    Pairs = [{{twice_dull(First) + twice_dull(One), twice_dull(A) + twice_dull(B), iolist_size(json:encode(twice_parts([twice_show(A), twice_show(B), SeenA, SeenB]))), map_size(Typed), A, B},
              ["With ", Field, " ", twice_show(A), ": ", SeenA, ". With ", twice_show(B), ": ", SeenB],
              case {Form, By} of {#{label := <<_, _/binary>> = Label}, {deed, _, _}} -> [" · with the button ", twice_foreign(Label)]; _ -> [] end
                  ++ [[" · when they choose ", twice_foreign(maps:get(choice, Form))] || is_map_key(choice, Form)]
                  ++ [[" · when they type ", Name, " ", twice_show(Value)] || {Name, Value} <- lists:sort(maps:to_list(Typed))]}
             || #{field := Field, by := Form, typed := Typed, what := What, values := [A | Others], seen := [First | Seen]} <- Flows, {B, One} <- lists:zip(Others, Seen), One =/= First,
                SeenA <- [twice_result(What, First, One)], SeenB <- [twice_result(What, One, First)]],
    %% Only what stands in the sentence decides, so every run has the same one.
    {_, Example, With} = lists:min(Pairs),
    {Example, With}.

twice_dull(One) when One =:= none; One =:= refused; One =:= <<>>; One =:= []; One =:= null; One =:= done -> 1;
twice_dull(_) -> 0.

twice_result(shows, 0, _) -> "nothing";
twice_result(shows, _, _) -> "the button";
twice_result(differs, A, B) -> twice_apart(A, B);
twice_result(_, none, _) -> "nothing";
twice_result(_, hidden, _) -> "nothing that they can see";
twice_result(_, One, _) when One =:= stored; One =:= refused; One =:= done -> atom_to_binary(One);
twice_result(_, {changes, Key}, _) -> ["changes ", Key];
twice_result(What, Seen, _) when What =:= keeps; is_tuple(What) -> lists:join(", ", [[Field, " ", twice_show(Value)] || {Field, Value} <- lists:sort(maps:to_list(Seen))]);
twice_result(_, {Status, Ran}, _) -> [integer_to_binary(Status), " ", case Ran of
    {ok, {done, Where, Words}} -> [twice_foreign(Words), " at ", twice_foreign(Where)];
    {ok, {go, Where}} -> ["at ", twice_foreign(Where)];
    {ok, {wrong, Field, Words}} -> [twice_foreign(Words), " at ", Field];
    {ok, {refused, Words}} -> twice_foreign(Words);
    _ -> "and no words"
end];
twice_result(_, Urls, Others) -> case Urls -- Others of [] -> "nothing"; [Url | _] -> twice_foreign(Url) end.

%% The first text that is another one in the two pages.
twice_apart(Same, Same) -> same;
twice_apart({text, A}, {text, _}) -> twice_foreign(A);
twice_apart(A, B) when is_tuple(A), is_tuple(B), tuple_size(A) =:= tuple_size(B) -> twice_apart(tuple_to_list(A), tuple_to_list(B));
twice_apart([A | As], [B | Bs]) -> case twice_apart(A, B) of same -> twice_apart(As, Bs); Text -> Text end;
twice_apart(A, _) -> case twice_text([A]) of <<>> -> "another part"; Text -> twice_foreign(Text) end.

%% A value of a record as the source writes it.
twice_show(Value) when is_binary(Value) -> twice_foreign(Value);
twice_show(Value) when is_integer(Value) -> integer_to_binary(Value);
twice_show(null) -> "Error(Nil)";
twice_show(true) -> "True";
twice_show(false) -> "False";
twice_show(Values) when is_list(Values) -> ["[", lists:join(", ", [twice_show(One) || One <- lists:sublist(Values, 2)]), [", .." || length(Values) > 2], "]"];
twice_show(Value) when is_map(Value) -> ["(", lists:join(", ", [[Name, ": ", twice_show(One)] || {Name, One} <- lists:sort(maps:to_list(Value))]), ")"].

%% A name from the forms stands as it is, and a text of somebody is cut where nobody reads on.
twice_foreign(Text) -> {foreign, case string:length(Text) > 60 of true -> iolist_to_binary([string:slice(Text, 0, 57), "..."]); false -> Text end}.
twice_parts(Text) when is_binary(Text) -> [Text];
twice_parts({foreign, Text}) -> [#{f => Text}];
twice_parts([]) -> [];
twice_parts([First | _] = Text) when is_integer(First) -> [unicode:characters_to_binary(Text)];
twice_parts(Parts) -> lists:append([twice_parts(One) || One <- Parts]).

twice_and([One]) -> One;
twice_and(All) -> [lists:join(", ", lists:droplast(All)), " and ", lists:last(All)].
twice_a(<<First, _/binary>> = Word) -> [case lists:member(First, "aeio") of true -> "an "; false -> "a " end, Word].
-endif.
