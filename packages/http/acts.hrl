%% The forms of the pages. A form that asks an act has no address of its own, so a browser sends
%% it to the page that shows it. The Kit generates what a program does with each act.
%%
%% own_act(Tag) is {Name, Does, Fields}. Does is none for an act that changes nothing, or
%% {change, Kind, At}, {publish, Kind, At}, {operation, Kind, Name, At}, {create, Kind, Form, Above}
%% or {child, Operation, At}: the kind of the record, and the place of its key in the act. Form is
%% value, or input for an operation of the program, and Above is none or {Kind, At} with the
%% record in which the new one lies. Fields is a list of {Name, At, Shape} with what goes into
%% the record. own_done(Act, Key, Page) and own_refused(Act, Why, Page) are the two
%% functions of the program with the words, for acts that it has. Page is the one with the form,
%% and Why has the words of the rule that refused, or {error, nil} if something else did.
%%
%% A form carries four values of the host. Version is the one of the record that the view has
%% read. Once names this form, so that a second press finds the receipt of the first. Offer has
%% the fields that somebody fills, and a keyed digest of all the rest: who got the form, what it
%% asks, every value that it fixes, Version and Once. So the service does nothing that no page
%% has offered to this person. Back is the page to return to, in the form to sign in.

%% The longest words that one page passes on to the next one, in bytes of a cookie.
-define(SAID_SIZE, 2000).

page_ask(Question) ->
    Host = get(aiv_host),
    Tag = make_ref(),
    Host ! {aiv_asked, self(), Tag, Question},
    receive {Tag, Answer} -> Answer end.

%% The renderer asks these two in the process of the view, which has neither the key nor the
%% person: whether this person gets the form of an act or of a session, and its hidden values.
page_offers(Act) -> page_ask({offers, Act}).
page_adds(Act, Fixed, Open) -> page_ask({offer, Act, Fixed, Open}).

%% What the page says about the form that it answers. It calls the program, so it belongs into
%% the process of a view.
page_refusal(plain, _) -> {error, nil};
page_refusal({error, nil}, _) -> {error, nil};
page_refusal({_, unknown_key}, Page) -> page_refusal({0, {unknown, <<>>, <<>>, []}}, Page);
page_refusal({_, stale}, Page) -> page_refusal({0, {stale, <<"-">>, <<>>, []}}, Page);
page_refusal({_, {act, Why, Act, Name, Form, Texts}}, Page) ->
    {ok, 'aiv@pages':refused({own_refused(Act, Why, Page), Name, Form, Texts}, Page)};
page_refusal({_, Refused}, Page) -> {ok, 'aiv@pages':refused(Refused, Page)}.

%% The listener has refused a request of another website and a body of more than ?MAX_FRAME.
%% Reading it takes the limits of a view.
page_act(Target, Headers, Given, Origin, Owner) ->
    Kind = case Headers of
        #{<<"content-type">> := <<"application/x-www-form-urlencoded", _/binary>>} -> form;
        _ -> none
    end,
    case 'aiv@pages':read(Target) of
        {error, nil} -> page_lost(Headers, Origin, Owner, page_person(Headers, Origin, Owner));
        {ok, Page} ->
            {_, _, _, _, Forms} = own_page(page_tag_of(Page)),
            {url, Address} = 'aiv@pages':address(Page),
            Show = fun(Status, Why) -> page_shown(Page, Address, Headers, Origin, Owner, {Status, Why}) end,
            case Forms andalso Kind =:= form andalso
                 page_run(fun() -> {ok, 'aiv@pages':sent(Given)} end, none, none) of
                false when Forms -> {page, 400, page_plain(), page_phrase(400)};
                false -> page_refused();
                {failed, Why, Place} -> page_failed(page_name(Page), Why, Place, Headers, Origin);
                {ok, stale} -> Show(409, stale);
                {ok, {refused, _, _, _, _} = Refused} -> Show(422, Refused);
                {ok, {ok, Act, Own, Form, Texts}} ->
                    page_do(Act, {Own, Form, Texts}, Show, Page, Headers, Origin, Owner)
            end
    end.

%% Where a person goes after an act, and the words that they read there.
page_done(Act, Key, Page, Headers, Origin, Owner, Person) ->
    Reader = case Person of nobody -> page_visitor(Owner); _ -> page_reader(Person, Owner) end,
    Ran = page_run(fun() ->
        case own_done(Act, Key, Page) of
            %% The compiler has put the address in the place of the page.
            {done, Where, Words} -> {ok, {Where, Words}};
            {go, Where} -> {ok, {Where, <<>>}}
        end
    end, Reader, none),
    case Ran of
        {ok, {Next, <<>>}} -> page_sent_to(act, Next, []);
        {ok, {Next, Said}} -> page_sent_to(act, Next, [page_saying(Headers, Origin, Owner, Person, Next, Said)]);
        nobody -> page_closed(Headers, Origin, Owner, Page, {error, nil});
        {failed, Why, Place} -> page_failed(page_name(Page), Why, Place, Headers, Origin)
    end.

%% Nobody knows whether the act is done, and the page with the form is unavailable.
%% Show the words on the fallback page or alone, without the submitted fields.
page_unknown(Page, Headers, Origin) ->
    Ran = page_run(fun() ->
        Words = 'aiv@pages':say(unknown, Page),
        case own_failed() of
            none -> {ok, none, Words};
            {ok, Html} -> {ok, 'aiv@pages':shown(Html, Page, {fun page_offers/1, fun page_adds/3, {error, nil}, Words})}
        end
    end, none, fun({offers, _}) -> {ok, false} end),
    case Ran of
        {ok, none, Words} -> {failed, 503, page_plain(), Words};
        {ok, Text} -> page_whole(503, page_alone(private), Text, false, Headers, Origin);
        _ -> {failed, 503, page_plain(), page_phrase(503)}
    end.

-ifndef(AIV_WEB).
%% Without a service no act does anything, so each one leads to a page.
page_do(Act, _, _, Page, Headers, Origin, Owner) ->
    page_done(Act, <<>>, Page, Headers, Origin, Owner, nobody).

page_saying(_, _, _, _, _, _) -> error(no_service).
-else.
page_do(Act, {Own, Form, Texts}, Show, Page, Headers, Origin, Owner) ->
    Person = page_person(Headers, Origin, Owner),
    case {own_act(page_tag_of(Act)), Person} of
        {{_, none, _}, _} when is_binary(Person); Person =:= nobody ->
            page_done(Act, <<>>, Page, Headers, Origin, Owner, Person);
        {_, nobody} -> page_closed(Headers, Origin, Owner, Page, {error, nil});
        {_, {failed, _, _}} -> page_unavailable(Person, Headers, Origin);
        {{_, Does, Fields}, _} ->
            Words = fun(Why) -> {act, Why, Act, Own, Form, Texts} end,
            Start = erlang:monotonic_time(microsecond),
            {Outcome, Told} = try
                Binding = page_binding(Act, {Own, Does, Fields}),
                {Version, Once} = page_offered(Person, Binding, Texts, Owner),
                {#{<<"key">> := Key}, Done} = page_service(page_intent(Does, Act, Fields, Version, Once), Person, Owner),
                true = Done =:= commit orelse Done =:= replay,
                {Done, fun() -> page_done(Act, Key, Page, Headers, Origin, Owner, Person) end}
            catch
                throw:aiv_denied -> {denied, {403, Words({error, nil})}};
                throw:aiv_rejected -> {reject, {422, Words({error, nil})}};
                throw:{aiv_rejected, Why} -> {reject, {422, Words({ok, Why})}};
                throw:{aiv_many, Event} ->
                    request_event(Event#{page => page_name(Page)}),
                    {too_many, {422, Words({ok, <<"too_many">>})}};
                throw:aiv_sent -> {sent, {409, {sent_before, Own, Form, Texts}}};
                throw:Old when Old =:= aiv_changed; Old =:= aiv_invalid -> {stale, {409, {stale, Own, Form, Texts}}};
                %% The answer of the database is lost, and the act may be done.
                _:_ -> {unavailable, {503, {unknown, Own, Form, Texts}}}
            end,
            %% The form can be out of date or of somebody else before the service hears who asks. So whoever
            %% has a session and no token any more hears first that they have to sign in, as a visitor does.
            Answer = case Told of {Refused, _} when Refused < 500 -> page_knows(Person, Owner, Told, nobody); _ -> Told end,
            Code = case Answer of {Number, _} -> Number; {failed, _, _} -> 503; _ -> 303 end,
            Answer =:= nobody orelse request_trace(transaction, outcome, Outcome, Code, Start),
            case Answer of
                nobody -> page_closed(Headers, Origin, Owner, Page, {error, nil});
                {failed, _, _} -> Show(503, {unknown, Own, Form, Texts});
                {Status, Refusal} -> Show(Status, Refusal);
                _ -> Answer()
            end
    end.

page_intent({change, Kind, At}, Act, Fields, Version, Once) ->
    {change, Kind, page_key(At, Act), Once, Version, page_fields(Fields, Act)};
page_intent({operation, Kind, Name, At}, Act, Fields, Version, Once) ->
    {operation, Kind, Name, page_key(At, Act), Once, Version, page_input(Fields, Act)};
page_intent({publish, Kind, At}, Act, _, Version, Once) -> {publish, Kind, page_key(At, Act), Once, Version};
page_intent({create, Kind, value, _}, Act, Fields, _, Once) -> {create, Kind, Once, {value, page_fields(Fields, Act)}};
page_intent({create, Kind, input, _}, Act, Fields, _, Once) -> {create, Kind, Once, {input, page_input(Fields, Act)}};
page_intent({child, Operation, At}, Act, Fields, _, Once) ->
    {record_op, page_key(At, Act), {write, Once, Operation, one, [page_fields(Fields, Act)]}}.

%% An operation that takes nothing from the person gets no input.
page_input([], _) -> none;
page_input(Fields, Act) -> page_fields(Fields, Act).

page_key(At, Act) ->
    {key, Key} = element(At, Act),
    try match = web_key(Key) catch error:_ -> throw(aiv_invalid) end,
    Key.

%% The values as the record has them. A String that may stay empty is a Result in an act.
page_fields(Fields, Act) -> maps:from_list([{Name, page_value(Shape, element(At, Act))} || {Name, At, Shape} <- Fields]).

page_value(string, {error, nil}) -> <<>>;
page_value(string, {ok, Text}) -> Text;
page_value({nullable, _}, {error, nil}) -> null;
page_value({nullable, Shape}, {ok, Value}) -> page_value(Shape, Value);
page_value({key, _}, {key, Key}) -> Key;
page_value({list, Shape}, Values) -> [page_value(Shape, Value) || Value <- Values];
page_value({enum, _, All}, Value) -> element(1, lists:keyfind(Value, 2, All));
page_value({record, _, _, Fields}, Value) ->
    maps:from_list(lists:zipwith(fun({Name, Shape}, Own) -> {Name, page_value(Shape, Own)} end, Fields, tl(tuple_to_list(Value))));
page_value(_, Value) -> Value.

%% A person gets the form of an act only if they may do it now, and a visitor gets none that
%% does something. So nobody fills in what the service refuses to them each time. In the same way
%% a visitor gets the form to sign in, and a person the button to sign out.
page_offer(Person, Owner, Back) ->
    fun({offers, Form}) when Form =:= sign_in_form; Form =:= sign_out_form ->
            case page_known(Person, Owner) of
                true -> {ok, Form =:= sign_out_form};
                false -> {ok, Form =:= sign_in_form};
                Other -> Other
            end;
       ({offers, Act}) ->
            case own_act(page_tag_of(Act)) of
                {_, none, _} -> {ok, true};
                _ when not is_binary(Person) -> {ok, false};
                {Name, Does, Fields} ->
                    case page_may(Does, Act, Fields, Person, Owner) of
                        unread -> {failed, unread, Name};
                        unavailable -> {failed, unavailable, <<>>};
                        May -> {ok, May}
                    end
            end;
       ({offer, sign_in_form, _, _}) -> {ok, [{<<"Back">>, Back} || Back =/= none]};
       ({offer, Act, Fixed, Open}) ->
            case own_act(page_tag_of(Act)) of
                {_, none, _} -> {ok, []};
                {_, Does, _} = Spec ->
                    put(page_offered, true),
                    Version = case page_mine(Does, Act) of
                        #{version := Seen} when element(1, Does) =/= child -> integer_to_binary(Seen);
                        _ -> <<>>
                    end,
                    Once = binary:encode_hex(crypto:strong_rand_bytes(16), lowercase),
                    Sum = page_sum(Person, page_binding(Act, Spec), Fixed, Open, Version, Once, Owner),
                    {ok, [{<<"Version">>, Version} || Version =/= <<>>] ++
                         [{<<"Once">>, Once}, {<<"Offer">>, iolist_to_binary(lists:join(<<",">>, [Sum | Open]))}]}
            end
    end.

%% Whether somebody has signed in. A token that nobody has is a visitor, and then the whole page
%% is the one of a visitor. What the view has read can have said it before. That holds for this
%% run of the view alone, because a connection can serve several people.
page_known(Person, Owner) when is_binary(Person) ->
    case get(page_known) of
        true -> true;
        false -> page_view_knows(Person, Owner, true, nobody)
    end;
page_known(_, _) -> false.

%% The rights of the service, as the act itself asks them. The role came with the record, so a
%% list with a button in each row asks nothing more. The rule decides about the values later.
page_may({create, Kind, _, none}, _, _, Person, Owner) -> page_granted({create, Kind, none}, Person, Owner);
%% The person still has to choose the record above the new one.
page_may({create, _, _, {_, At}}, Act, _, _, _) when element(At, Act) =:= '$blank' -> true;
page_may({create, Kind, _, {Above, At}}, Act, _, Person, Owner) ->
    {key, Key} = element(At, Act),
    page_granted({create, Kind, case is_map_key({Above, Key}, get(page_kept)) of true -> {read, Above, Key}; false -> Key end}, Person, Owner);
page_may({child, _, At}, Act, _, _, _) when element(At, Act) =:= '$blank' -> true;
page_may(Doing, Act, Fields, Person, Owner) ->
    case {element(1, Doing), page_mine(Doing, Act)} of
        {child, #{role := Role}} -> Role =/= denied;
        {child, unread} -> page_granted({child, page_key(element(3, Doing), Act)}, Person, Owner);
        {_, unread} -> unread;
        {change, #{role := Role, open := Open}} ->
            record_writes(element(2, Doing), Role) andalso Open
                andalso record_changes(element(2, Doing), Role, [Name || {Name, _, _} <- Fields])
                andalso page_draft(Act, Fields);
        {operation, #{role := Role} = Mine} ->
            record_writes(element(2, Doing), Role) andalso page_suits(Doing, Act, Fields, Mine);
        {publish, #{role := Role, open := Open, version := Version}} ->
            Role =:= editor andalso Open andalso
                page_granted({publish, page_key(element(3, Doing), Act), Version}, Person, Owner)
    end.

%% A button has every value, so the host tries its operation before it offers it, and nobody gets
%% one that the operation refuses now. In a form somebody still has to give some values. The
%% host guesses none: whoever has the rights sees the form, and the words of a refusal say why.
-ifdef(AIV_KINDS).
page_suits({operation, Kind, Name, _}, Act, Fields, Mine) ->
    lists:member('$blank', tuple_to_list(Act)) orelse
        people_suits(Kind, Name, case Fields of
            [] -> none;
            _ -> #{Field => page_value(Shape, element(At, Act)) || {Field, At, Shape} <- Fields}
        end, Mine).
-else.
page_suits(_, _, _, _) -> true.
-endif.

-ifdef(AIV_KINDS).
page_draft(_, _) -> true.
-else.
%% Only a publication gives the field of the drafts another value.
page_draft(Act, Fields) ->
    {_, Field, _, _} = gate_policy(),
    case lists:keyfind(Field, 1, Fields) of
        {_, At, Shape} when element(At, Act) =/= '$blank' -> page_value(Shape, element(At, Act)) =:= <<"Draft">>;
        _ -> true
    end.
-endif.

%% Several forms of one page can ask the same.
page_granted(What, Person, Owner) ->
    case get(page_rights) of
        #{What := May} -> May;
        Rights ->
            May = page_ask_right(What, Person, Owner),
            put(page_rights, Rights#{What => May}),
            May
    end.

page_ask_right({create, Kind, {read, Above, Key}}, _, _) ->
    case get(page_read) of #{{Above, Key} := #{role := Role}} -> record_grows(Kind, Role); _ -> false end;
page_ask_right({create, Kind, none} = What, Person, Owner) ->
    get(page_known) =:= true andalso record_owns(Kind) orelse page_asks_right(What, Person, Owner);
page_ask_right(What, Person, Owner) -> page_asks_right(What, Person, Owner).

page_asks_right(What, Person, Owner) ->
    %% Exhaustion stops the view. It is not a refusal of this act.
    page_spend(1),
    try {_, read} = page_service({may, What}, Person, Owner), true
    catch throw:_ -> false; _:_ -> unavailable end.

%% What the view has read of the record of an act. If it read the record twice, that is the
%% first time: then the act is out of date and never overwrites what nobody has seen.
page_mine({create, _, _, _}, _) -> unread;
page_mine({child, _, At}, Act) ->
    {key, Key} = element(At, Act),
    case [Mine || {{_, Own}, Mine} <- maps:to_list(get(page_read)), Own =:= Key] of [Mine] -> Mine; _ -> unread end;
page_mine(Doing, Act) ->
    {key, Key} = element(element(tuple_size(Doing), Doing), Act),
    maps:get({element(2, Doing), Key}, get(page_read), unread).

page_noted(Kind, #{<<"key">> := Key, <<"version">> := Version, <<"role">> := Role, <<"open">> := Open} = Raw) ->
    Read = get(page_read),
    is_map_key({Kind, Key}, Read) orelse begin
        put(page_read, Read#{{Kind, Key} => #{version => Version, role => Role, open => Open, key => Key,
                                              whole => maps:get(<<"whole">>, Raw, none), now => maps:get(<<"now">>, Raw, none)}}),
        page_names(Kind, Raw)
    end,
    ok.

%% The keys of other records in what the view gets, for the first question about one of them.
-ifdef(AIV_KINDS).
page_names(Kind, #{<<"value">> := Value}) ->
    [put(page_beside, All#{Of => maps:put(Key, true, maps:get(Of, All, #{}))})
     || {Of, Key} <- kind_keys(own_shape(Kind), Value), All <- [get(page_beside)]].
-else.
page_names(_, _) -> ok.
-endif.

%% The name of an act can stay the same when a new program changes the operation,
%% the meaning of its fields or which fields a reader sees. Bind a version to
%% that interpretation and to the key it came from. A creation has no version.
page_binding(_, {Name, {create, _, _, _}, _}) -> Name;
page_binding(_, {Name, {child, _, _}, _}) -> Name;
page_binding(Act, {_, Does, _} = Spec) ->
    {key, Key} = element(element(tuple_size(Does), Does), Act),
    {Spec, Key, page_projection(element(2, Does))}.

-ifdef(AIV_KINDS).
page_projection(Kind) -> maps:with([tag, roles, least], kind(Kind)).
-else.
page_projection(_) -> element(4, gate_policy()).
-endif.

page_sum(Person, Binding, Fixed, Open, Version, Once, Owner) ->
    {_, {_, Seal}} = session_store(Owner),
    %% A browser sends every kind of line break as the same one.
    Lines = [{Own, binary:replace(binary:replace(Text, <<"\r\n">>, <<"\n">>, [global]), <<"\r">>, <<"\n">>, [global])} || {Own, Text} <- Fixed],
    Bytes = term_to_binary({Person, Binding, Lines, Open, Version, Once}, [deterministic]),
    base64:encode(seal_index(Seal, <<"offer">>, Bytes), #{mode => urlsafe, padding => false}).

%% The version and the name of the form that came back, if a page has offered it as it is.
page_offered(Person, Binding, Texts, Owner) ->
    One = fun(Own) -> case [Text || {Given, Text} <- Texts, Given =:= Own] of [Text] -> Text; [] -> <<>>; _ -> throw(aiv_changed) end end,
    [Sum | Open] = binary:split(One(<<"Offer">>), <<",">>, [global]),
    {Version, Once} = {One(<<"Version">>), One(<<"Once">>)},
    Fixed = [Pair || {<<First, _/binary>> = Own, _} = Pair <- Texts, First < $A orelse First > $Z, not lists:member(Own, Open)],
    Wanted = page_sum(Person, Binding, Fixed, Open, Version, Once, Owner),
    byte_size(Sum) =:= byte_size(Wanted) andalso crypto:hash_equals(Sum, Wanted) orelse throw(aiv_changed),
    {case Version of <<>> -> 0; _ -> binary_to_integer(Version) end, Once}.

%% The words about an act travel in a cookie to the page after it, and never in its address,
%% where a link could put any sentence. The cookie is sealed and says for whom, for which page
%% and for how long it is good.
-define(SAID_SECONDS, 60).

page_saying(Headers, Origin, Owner, Person, Where, Words) ->
    Short = case Words of
        <<Start:?SAID_SIZE/binary, _, _/binary>> ->
            Whole = case unicode:characters_to_binary(Start) of {_, Good, _} -> Good; Good -> Good end,
            <<Whole/binary, "…"/utf8>>;
        _ -> Words
    end,
    {_, {_, Seal}} = session_store(Owner),
    Ends = erlang:system_time(second) + ?SAID_SECONDS,
    Bytes = <<Ends:64, (crypto:hash(sha256, [Person, 0, Where]))/binary, Short/binary>>,
    Sealed = seal_row(Seal, <<"said">>, [], Bytes),
    page_set_cookie(said, Headers, Origin, base64:encode(Sealed, #{mode => urlsafe, padding => false}), integer_to_binary(?SAID_SECONDS)).

page_said(Headers, Origin, Owner, Person, Address) ->
    try
        <<_, _/binary>> = Given = page_cookie(said, Headers, Origin),
        {_, {_, Seal}} = session_store(Owner),
        <<Ends:64, For:32/binary, Words/binary>> =
            seal_row_open(Seal, <<"said">>, [], base64:decode(Given, #{mode => urlsafe, padding => false})),
        For = crypto:hash(sha256, [Person, 0, Address]),
        true = Ends > erlang:system_time(second),
        Words
    catch error:_ -> <<>> end.
-endif.
