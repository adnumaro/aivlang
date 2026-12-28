#!/usr/bin/env escript
%% The format of everything that a service stores (packages/server/seal.hrl): the published
%% answers of the cipher, and what a sealed value refuses. No database, no service and invented
%% data. Any failure ends it with an error.
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).
-include("../../../../packages/server/seal.hrl").

aiv_shape() -> case get(shape) of undefined -> <<"typed">>; Shape -> Shape end.
stored(#{<<"id">> := _, <<"key">> := _, <<"version">> := _, <<"value">> := _}) -> ok.

main([]) ->
    ok = seal_known(),
    accumulated(),
    derived(),
    keys(),
    person(),
    erased(),
    silent(),
    versions(),
    guesses(),
    parts(),
    holders(),
    heads(),
    names(),
    bytes(),
    sizes(),
    rows(),
    readings(),
    forms(),
    same().

%% https://c2sp.org/XAES-256-GCM, the accumulated answer of 10,000 rounds.
accumulated() ->
    Stream = crypto:hash_xof(shake128, <<>>, 8 * 6000000),
    <<"e6b9edf2df6cec60c8cbd864e2211b597fb69a529160cd040d56c0c210081939">> =
        binary:encode_hex(crypto:hash_xof(shake128, rounds(10000, Stream, []), 256), lowercase).

rounds(0, _, Done) -> lists:reverse(Done);
rounds(N, <<Key:32/binary, Nonce:24/binary, Size, Text:Size/binary, Long, Bound:Long/binary, Rest/binary>>, Done) ->
    <<_:24/binary, Answer/binary>> = Sealed = seal_gcm(seal_key(Key), Nonce, Bound, Text),
    Text = open_gcm(seal_key(Key), Bound, Sealed),
    rounds(N - 1, Rest, [Answer | Done]).

%% The key of each value is the CMAC of OTP over the two blocks of XAES.
derived() ->
    [begin
        {Key, <<Context:12/binary, Rest/binary>> = Nonce} = {random(32), random(24)},
        Cmac = fun(N) -> crypto:mac(cmac, aes_256_cbc, Key, <<N:16, $X, 0, Context/binary>>) end,
        {Own, Rest} = seal_derive(seal_key(Key), Nonce),
        Own = <<(Cmac(1))/binary, (Cmac(2))/binary>>
    end || _ <- lists:seq(1, 1000)].

random(Size) -> crypto:strong_rand_bytes(Size).

%% The row with the wrapped keys opens with its root, in its namespace and for its program.
keys() ->
    [Root, Next] = [random(32), random(32)],
    [Shop, Desk] = [seal_scope([<<"postgres">>, Name]) || Name <- [<<"shop">>, <<"desk">>]],
    [{?SEALS, 1, Seals}, {?FINDS, 1, Finds}, {?WRAPS, 1, Wraps}, {?REFERS, 1, Refers}] = Keys = seal_new(),
    4 = length(lists:usort([Seals, Finds, Wraps, Refers])),
    [Mark, <<1, _/binary>> = Sealed] = Row = seal_wrap(Root, Shop, <<"typed">>, Keys),
    {8, 297} = {byte_size(Mark), byte_size(Sealed)},
    Keys = seal_unwrap(Root, Shop, <<"typed">>, Row),
    Keys = seal_unwrap(Next, Shop, <<"typed">>, seal_wrap(Next, Shop, <<"typed">>, Keys)),
    other_root = seal_unwrap(Next, Shop, <<"typed">>, Row),
    other_root = seal_unwrap(Root, Desk, <<"typed">>, Row),
    closed = seal_unwrap(Root, Desk, <<"typed">>, [seal_mark(Root, Desk), Sealed]),
    closed = seal_unwrap(Root, Shop, <<"other">>, Row),
    closed = seal_unwrap(Root, Shop, <<"typed">>, [Mark, <<>>]),
    [begin
        <<Before:At/binary, Byte, After/binary>> = Sealed,
        closed = seal_unwrap(Root, Shop, <<"typed">>, [Mark, <<Before/binary, (Byte bxor 1), After/binary>>])
    end || At <- lists:seq(0, byte_size(Sealed) - 1)],
    %% After a leak only the key for the references to people stays. A value of before does not open
    %% any more, and a service with the old keys has another proof.
    [{?SEALS, 2, NextSeals}, {?FINDS, 2, NextFinds}, {?WRAPS, 2, NextWraps}, {?REFERS, 1, Refers}] = Renewed = seal_renew(Keys),
    [{?SEALS, 1, _}, {?FINDS, 1, _}, {?WRAPS, 1, _}, {?REFERS, 1, Refers}] = seal_renew([{?SEALS, 255, Seals}, {?FINDS, 255, Finds}, {?REFERS, 1, Refers}]),
    7 = length(lists:usort([Seals, Finds, Wraps, Refers, NextSeals, NextFinds, NextWraps])),
    %% No key ever has the number 0, which in front of a value is free for another form.
    [] = [Last || Last <- lists:seq(0, 255), {_, 0, _} <- seal_renew([{?SEALS, Last, Seals}, {?REFERS, 1, Refers}])],
    [Before, After] = [seal_keys(Shop, <<"typed">>, Own) || Own <- [Keys, Renewed]],
    false = maps:get(proof, Before) =:= maps:get(proof, After),
    refused(After, seal_frame(Before, 0, command(<<"one">>, 0))),
    refused(Before, seal_frame(After, 0, command(<<"one">>, 0))),
    {1, 2, Refers, Refers} = {maps:get(number, Before), maps:get(number, After), maps:get(refers, Before), maps:get(refers, After)}.

%% The row of a person opens for their number alone, and every name leaves the same size.
person() ->
    [Shop, Desk] = [seal_scope([<<"postgres">>, Name]) || Name <- [<<"shop">>, <<"desk">>]],
    Service = seal_new(),
    #{people := Here} = Seal = seal_keys(Shop, <<"typed">>, Service),
    [Ana, Bob] = [seal_person(random(16)) || _ <- [1, 2]],
    Keys = seal_somebody(Seal, <<"ana">>),
    [{?SEALS, 1, <<_:32/binary>>}, {?REFERS, 1, <<Refers:16/binary>>}, {?NAMES, 1, <<"ana">>}] = Keys,
    <<1, Sealed/binary>> = Row = seal_keep(Here, Ana, Keys),
    Keys = seal_kept(Here, Ana, Row),
    #{name := <<"ana">>, refers := Refers} = seal_who(Keys),
    %% Another person, the service, no row at all, another namespace or program with the same keys,
    %% the same key under another number, and the key that seals everything else.
    closed = seal_kept(Here, Bob, Row),
    closed = seal_kept(Here, seal_service(), Row),
    closed = seal_kept(Here, Ana, nil),
    [closed = seal_kept(maps:get(people, seal_keys(Scope, Shape, Service)), Ana, Row) || {Scope, Shape} <- [{Desk, <<"typed">>}, {Shop, <<"other">>}]],
    #{seals := #{1 := Key}} = Here,
    closed = seal_kept(Here, Ana, <<2, Sealed/binary>>),
    closed = seal_kept(Here#{number := 2, seals := #{2 => Key}}, Ana, <<2, Sealed/binary>>),
    closed = seal_kept(Seal, Ana, Row),
    closed = seal_kept(Here, Ana, seal_keep(Seal#{scope := [Shop, <<"typed">>]}, Ana, Keys)),
    Longest = seal_somebody(Seal, binary:copy(<<"n">>, 128)),
    %% The longest name still leaves room for a second key, also if that person is closed.
    [297] = lists:usort([byte_size(seal_keep(Here, Ana, Own)) || Own <- [seal_ends(Ana, Longest, 1) ++ [{?SEALS, 2, random(32)}]
        | [seal_somebody(Seal, binary:copy(<<"n">>, Size)) || Size <- [1, 3, 64, 127, 128]]]]),
    %% A row says something that this program does not know, such as that somebody has gone away. Then it
    %% takes nothing from it. What a row says from 128 on it may pass over.
    [closed = seal_kept(Here, Ana, seal_keep(Here, Ana, Keys ++ [{Use, 1, <<"until some day">>}])) || Use <- [0, 8, 127]],
    [More = seal_kept(Here, Ana, seal_keep(Here, Ana, More)) || Use <- [128, 255], More <- [Keys ++ [{Use, 1, <<"a note">>}]]],
    %% Nobody is somebody without the 16 bytes, and the failure shows no key.
    [closed = seal_who(lists:keydelete(Use, 1, Keys)) || Use <- [?REFERS, ?NAMES]],
    %% Two people called the same have nothing in common.
    [{_, _, One}, {_, _, Two} | _] = Keys,
    [{_, _, Three}, {_, _, Four} | _] = seal_somebody(Seal, <<"ana">>),
    4 = length(lists:usort([One, Two, Three, Four])),
    %% Another name keeps the rest. A leak ends only the key for their data, and the one of their row.
    [{?SEALS, 1, One}, {?REFERS, 1, Two}, {?NAMES, 1, <<"ana.gil">>}] = seal_called(Keys, <<"ana.gil">>),
    #{people := Later} = Renewed = seal_keys(Shop, <<"typed">>, seal_renew(Service)),
    [{?SEALS, 2, Five}, {?REFERS, 1, Two}, {?NAMES, 1, <<"ana">>}] = seal_beside(Renewed, Keys),
    false = Five =:= One,
    closed = seal_kept(Later, Ana, Row).

%% What a row says about somebody who is closed or erased. A second program reads it from these bytes.
erased() ->
    #{people := Here} = Seal = seal_keys(<<"shop">>, <<"typed">>, seal_new()),
    [Ana, Client, Whole] = [seal_person(random(16)), seal_standing(), random(32)],
    [Person, Record] = [seal_somebody(Seal, <<"ana">>), seal_stands(Seal, Whole)],
    When = 1799020800,
    Again = fun(Holder, Keys) -> Row = seal_keep(Here, Holder, Keys), 297 = byte_size(Row), seal_kept(Here, Holder, Row) end,
    %% Whoever is closed has everything of before, and is as before again without this entry.
    [{open, {1, Opens}}, {open, {1, _}}] = [{seal_state(Keys), seal_opens(Keys)} || Keys <- [Person, Record]],
    [begin
        Closed = Again(Holder, seal_ends(Holder, Keys, When)),
        {Keys, [{7, 1, <<0, 0, 0, 0, 16#6B, 16#3A, 16#E1, 16#00, More/binary>>}]} = lists:split(length(Keys), Closed),
        {Random, {ends, When}} = {byte_size(More), seal_state(Closed)},
        Keys = seal_back(Closed)
    end || {Holder, Keys, Random} <- [{Ana, Person, 16}, {Client, Record, 0}]],
    {ends, {1, Opens}} = seal_opens(seal_ends(Ana, Person, When)),
    %% Whoever is erased has no key, no 16 bytes and no name. A record keeps the digest of its name.
    [begin
        [{6, 1, <<State, When:64, Hides:16/binary>>}] = Gone = Again(Ana, seal_erased(Ana, Person, State, When)),
        {Hides, {erased, State, When}, erased, none, closed} = {seal_hides(Gone), seal_state(Gone), seal_opens(Gone), seal_says(Gone), seal_who(Gone)},
        [{6, 1, <<State, When:64>>}, {4, 1, Whole}] = Left = Again(Client, seal_erased(Client, Record, State, When)),
        {none, {erased, State, When}, erased, Whole} = {seal_hides(Left), seal_state(Left), seal_opens(Left), seal_says(Left)}
    end || State <- [1, 2]],
    %% Each step has other random bytes, so two copies of the table do not say which one it was.
    3 = length(lists:usort([seal_hides(Keys) || Keys <- [seal_ends(Ana, Person, When), seal_ends(Ana, Person, When), seal_erased(Ana, Person, 1, When)]])),
    %% With any other form of one of the two entries, twice or together, the row is closed for this program.
    Odd = fun(Holder, Entries) -> closed = seal_kept(Here, Holder, seal_keep(Here, Holder, Person ++ Entries)) end,
    [Odd(Ana, Entries) || Entries <- [[{Use, 1, Text}] || Use <- [?ERASED, ?ENDS], Text <- [<<>>, <<1>>, <<When:64>>, <<1, When:64>>, random(23), random(26)]]
        ++ [[{?ERASED, 1, <<State, When:64, 0:128>>}] || State <- [0, 3, 255]] ++ [[{Use, 2, Text}] || {Use, Text} <- [{?ERASED, <<1, When:64, 0:128>>}, {?ENDS, <<When:64, 0:128>>}]]
        ++ [[One, Two] || All <- [[{?ERASED, 1, <<1, When:64, 0:128>>}, {?ENDS, 1, <<When:64, 0:128>>}]], One <- All, Two <- All]],
    [Odd(Client, [Entry]) || Entry <- [{?ENDS, 1, <<When:64, 0:128>>}, {?ERASED, 1, <<2, When:64, 0:128>>}]],
    [Odd(seal_service(), [Entry]) || Entry <- [{?ENDS, 1, <<When:64>>}, {?ERASED, 1, <<2, When:64>>}]].

%% Whatever fails while it holds keys shows none of them, neither in its reason nor in its trace.
silent() ->
    Keys = seal_new(),
    Seal = seal_keys(<<"shop">>, <<"typed">>, Keys),
    [I, K, V, <<_, Rest/binary>> = Frame] = seal_frame(Seal, 0, command(<<"one">>, 0)),
    Cut = binary:part(Frame, 0, 60),
    %% The keys of people are in the same map. Whose key is missing or another one is no secret.
    {[Ana, Bob], Own} = {[seal_person(<<Who:128>>) || Who <- [1, 2]], random(32)},
    Of = fun(Holder) -> Seal#{holders => #{Holder => {1, seal_key(Own)}}} end,
    Value = maps:get(<<"value">>, command(<<"one">>, 0)),
    Hers = fun(At) -> seal_frame(Of(At), 0, command(<<"one">>, 0), seal_texts(command(<<"one">>, 0), [{[Ana], Value}])) end,
    [_, _, _, Whole] = About = Hers(Ana),
    {Parts, _} = open_head(Seal, 0, [I, K, V, byte_size(Whole), Whole]),
    Zeros = <<(binary:part(Whole, 0, byte_size(Whole) - 100))/binary, 0:800>>,
    Part = fun(Bytes) -> open_parts(Of(Ana), 0, [I, K, V, Bytes], Parts, fun(_, _) -> true end) end,
    Tries = [fun() -> open_frame(Seal, 0, [I, K, V, Bytes]) end || Bytes <- [Cut, <<7, Rest/binary>>, <<0, Rest/binary>>, <<Frame/binary, 0:(?MAX_SEALED * 8)>>]]
        ++ [fun() -> open_head(Seal, 0, [I, K, V, byte_size(Frame), Bytes]) end || Bytes <- [Cut, <<7, Rest/binary>>]]
        ++ [fun() -> seal_frame(Seal, 0, One, [<<>>, <<>>]) end || One <- [#{}, #{<<"value">> => #{}}]]
        ++ [fun() -> seal_keys(<<"shop">>, <<"typed">>, Keys ++ [{?FINDS, 2, random(32)}]) end, fun() -> Hers(Bob) end]
        ++ [fun() -> Part(Bytes) end || Bytes <- [Zeros, binary:part(Whole, 0, 20), binary:part(Whole, 0, byte_size(Whole) - 1), <<>>]]
        ++ [fun() -> open_frame(Other, 0, About) end || Other <- [Seal, Of(Bob), (Of(Ana))#{holders := #{Ana => {2, seal_key(Own)}}}, (Of(Ana))#{holders := #{Ana => {1, seal_key(random(32))}}}]],
    [begin
        Shown = try Try() of _ -> opened catch _:Reason:Stack -> term_to_binary({Reason, Stack}) end,
        false = Shown =:= opened,
        [nomatch = binary:match(Shown, Key) || Key <- [Own | [Key || {_, _, Key} <- Keys]]]
    end || Try <- Tries].

%% A namespace with the keys of two generations.
space(Name) ->
    #{scope => Name, number => 2, index => random(32), seals => #{1 => seal_key(random(32)), 2 => seal_key(random(32))}}.

command(Key, V) -> command(Key, V, <<"Calle Mayor 1">>).
command(Key, V, Address) ->
    #{<<"id">> => <<"request-", Key/binary, "-", (integer_to_binary(V))/binary>>, <<"key">> => Key, <<"version">> => V, <<"kind">> => <<"order">>,
      <<"actor">> => <<"somebody">>, <<"value">> => #{<<"total">> => 10, <<"address">> => Address}}.

refused(Seal, Row) -> refused(Seal, 0, Row).
refused(Seal, Position, Row) -> refused = try open_frame(Seal, Position, Row) of _ -> opened catch error:_ -> refused end.

%% A version opens in its own place alone, and with the key that it names.
versions() ->
    Seal = space(<<"shop">>),
    Command = command(<<"one">>, 0),
    [Request, Entity, 1, Frame] = Row = seal_frame(Seal, 0, Command),
    {Command, [About, <<Salt:16/binary, Fields/binary>>] = Texts} = open_frame(Seal, 0, Row),
    [About, <<Fresh:16/binary, Fields/binary>>] = seal_texts(Command),
    false = Salt =:= Fresh,
    [Other, Another, 2, _] = seal_frame(Seal, 0, command(<<"two">>, 1)),
    %% The same key in a record of another kind is another record.
    [_, Kind, 1, _] = seal_frame(Seal, 0, Command#{<<"kind">> := <<"client">>}),
    true = Kind =/= Entity,
    [refused(Seal, Moved) || Moved <- [
        [Other, Entity, 1, Frame], [Request, Another, 1, Frame], [Request, Kind, 1, Frame], [Request, Entity, 2, Frame]]],
    refused(Seal, 1, Row),
    refused(Seal#{scope := <<"other">>}, Row),
    %% Another namespace has other keys, and a namespace whose key was replaced has no first one.
    refused((space(<<"shop">>))#{index := maps:get(index, Seal)}, Row),
    <<2, Rest/binary>> = Frame,
    [refused(Seal, [Request, Entity, 1, <<Number, Rest/binary>>]) || Number <- [0, 1, 3]],
    %% Whoever seals a version again passes on its texts, and with them the salt.
    [_, _, _, <<1, _/binary>> = First] = Old = seal_frame(Seal#{number := 1}, 0, Command, Texts),
    {Command, Texts} = open_frame(Seal, 0, Old),
    refused(Seal#{seals := maps:remove(1, maps:get(seals, Seal))}, Old),
    %% A value has a key of its own, which opens no other value under the same key.
    #{seals := #{1 := Key}} = Seal,
    {[A, B], Place} = {[random(24), random(24)], <<"place">>},
    {Own, Iv} = seal_derive(Key, A),
    <<_:24/binary, Body:4/binary, Tag/binary>> = seal_gcm(Key, B, Place, <<"text">>),
    error = crypto:crypto_one_time_aead(aes_256_gcm, Own, Iv, Body, Place, Tag, false),
    %% Two seals of one command have nothing in common but the number and the sizes.
    [_, _, _, <<1, Size:24, _/binary>> = Second] = seal_frame(Seal#{number := 1}, 0, Command),
    {<<1, Size:24>>, Whole} = {binary:part(First, 0, 4), byte_size(First)},
    Whole = byte_size(Second),
    false = binary:part(First, 4, 24) =:= binary:part(Second, 4, 24).

%% Once the fields of a version are destroyed, not even the keys of the service test a guess about
%% what its request held.
guesses() ->
    Seal = space(<<"shop">>),
    Ask = fun(Phone) -> {write, #{<<"phone">> => Phone, <<"total">> => 10}} end,
    Right = Ask(<<"600000123">>),
    [I, K, V, <<_, Size:24, Head:Size/binary, Part/binary>> = Frame] = Row = seal_frame(Seal, 0, (command(<<"one">>, 0))#{<<"asked">> => Right}),
    {#{<<"asked">> := Asked}, [About, Fields]} = open_frame(Seal, 0, Row),
    {true, false} = {Asked =:= seal_asked(Fields, Right), Asked =:= seal_asked(Fields, Ask(<<"600000124">>))},
    Left = <<2, Size:24, Head/binary, 0:(bit_size(Part))>>,
    refused(Seal, [I, K, V, Left]),
    {_, About} = open_head(Seal, 0, [I, K, V, byte_size(Frame), Left]),
    #{<<"asked">> := Asked} = json:decode(About),
    #{index := Index} = Seal,
    Plain = [binary:encode_hex(crypto:hash(sha256, Bytes), lowercase) || Bytes <- [term_to_binary(Right, [deterministic]), seal_bound(seal_form(Right))]],
    false = lists:member(Asked, Plain ++ [seal_asked(Salt, Right) || Salt <- [<<0:128>>, Head, Index]]).

%% A part belongs to its head. The parts of two seals of the same row do not open in each other's
%% place, although the row, the key, the fields and the sizes are the same.
parts() ->
    Seal = space(<<"shop">>),
    Seen = [begin
        [I, K, V, Frame] = seal_frame(Seal, 0, command(<<"one">>, 0, Address)),
        <<Number, Size:24, Head:Size/binary, Part/binary>> = Frame,
        {[I, K, V], <<Number, Size:24, Head/binary>>, Part}
    end || Address <- [<<"Calle Mayor 1">>, <<"Calle Mayor 2">>]],
    [{Row, First, One}, {Row, Second, Two}] = Seen,
    true = byte_size(One) =:= byte_size(Two),
    {#{<<"value">> := #{<<"address">> := <<"Calle Mayor 1">>}}, _} = open_frame(Seal, 0, Row ++ [<<First/binary, One/binary>>]),
    [refused(Seal, Row ++ [Mixed]) || Mixed <- [<<First/binary, Two/binary>>, <<Second/binary, One/binary>>,
        <<First/binary, One/binary, Two/binary>>, First, <<First/binary, 0:(byte_size(One) * 8)>>]],
    %% A head that names other fields, a part of two holders or no part at all: whoever has the key
    %% could write them, and this version of the host refuses each.
    Command = command(<<"one">>, 0),
    [refused(Seal, forged(Seal, Command, Names, Told)) || {Names, Told} <- [
        {[<<"address">>], fun(Size, Names) -> [[Size, [], Names]] end},
        {[<<"address">>, <<"phone">>, <<"total">>], fun(Size, Names) -> [[Size, [], Names]] end},
        {[<<"address">>, <<"total">>], fun(Size, Names) -> [[Size, [<<"01">>], Names]] end},
        {[<<"address">>, <<"total">>], fun(Size, Names) -> [[Size, [], Names], [0, [], []]] end},
        {[<<"address">>, <<"total">>], fun(Size, Names) -> [[Size, [], Names, <<"more">>]] end},
        {[<<"address">>, <<"total">>], fun(Size, Names) -> [[Size, [], Names], [0, [<<"01">>], [], <<"more">>]] end},
        {[<<"address">>, <<"total">>], fun(_, _) -> [] end}]],
    {Command, _} = open_frame(Seal, 0, forged(Seal, Command, [<<"address">>, <<"total">>], fun(Size, Names) -> [[Size, [], Names]] end)).

forged(#{seals := Keys, number := Number} = Seal, Command, Names, Told) ->
    [I, K, V] = Row = seal_metadata(Seal, Command),
    [About, Fields] = seal_texts(Command),
    {Key, Nonce} = {maps:get(Number, Keys), random(24)},
    Part = seal_text(Key, random(24), seal_part(Seal, Number, 0, Row, Nonce, [], Names), seal_pad(Fields)),
    Parts = iolist_to_binary(json:encode(Told(byte_size(Part), Names))),
    Text = seal_pad([<<(byte_size(Parts)):32>>, Parts, About]),
    Size = iolist_size(Text) + 40,
    [I, K, V, <<Number, Size:24, (seal_text(Key, Nonce, seal_head(Seal, Number, 0, Row, Size), Text))/binary, Part/binary>>].

%% A version about two people and about a record that stands for a third one. Each part opens with
%% the key of its holder, and only in its own version.
holders() ->
    Seal = space(<<"shop">>),
    [Ana, Bob, Client] = All = [seal_person(<<1:128>>), seal_person(<<2:128>>), <<3, 1:128>>],
    Keys = #{Holder => {2, seal_key(random(32))} || Holder <- All},
    Ours = Seal#{holders => Keys},
    Ask = {operation, <<"call">>, #{<<"phone">> => <<"600000123">>}},
    %% Bob has sent the request, and nothing in it is about him.
    Values = [{[], #{<<"total">> => 10}}, {[Ana], #{<<"address">> => <<"Calle Mayor 1">>, <<"name">> => <<"Ana">>}}, {[Bob], #{}}, {[Client], #{<<"note">> => <<"Late">>}}],
    Command = (command(<<"one">>, 0))#{<<"value">> := lists:foldl(fun({_, Value}, Known) -> maps:merge(Known, Value) end, #{}, Values), <<"asked">> => Ask},
    [_ | Laid] = Texts = seal_texts(Command, Values),
    [I, K, V, Frame] = Row = seal_frame(Ours, 0, Command, Texts),
    {#{<<"value">> := Value, <<"asked">> := Asked} = Opened, Texts} = open_frame(Ours, 0, Row),
    Value = maps:get(<<"value">>, Command),
    %% The digest of the request needs the salt of every part.
    Asked = seal_asked(Laid, Ask),
    [false = Asked =:= seal_asked(lists:delete(Part, Laid), Ask) || Part <- Laid],
    %% The seal passes on whatever a head says. Which names it can have is for the host.
    Longer = Command#{<<"later">> => [1, 2]},
    {#{<<"later">> := [1, 2]}, Kept} = open_frame(Ours, 0, seal_frame(Ours, 0, Longer, seal_texts(Longer, Values))),
    {#{<<"later">> := [1, 2]}, Kept} = open_frame(Ours, 0, seal_frame(Ours, 0, Longer, Kept)),
    %% Whoever is erased takes their fields along and nothing else, and another seal has nothing in their place.
    Gone = Ours#{holders := Keys#{Ana := erased}},
    {#{<<"value">> := Left}, [About | Rest]} = open_frame(Gone, 0, Row),
    Left = Value#{<<"address">> := null, <<"name">> := null},
    {[Ana], [<<"address">>, <<"name">>], erased} = lists:nth(2, Rest),
    [About, {[], [<<"address">>, <<"name">>, <<"total">>], _}, {[Bob], [], _}, {[Client], [<<"note">>], _}] = Settled = seal_settled([About | Rest]),
    {#{<<"value">> := Left}, Settled} = open_frame(Gone, 0, seal_frame(Gone, 0, Opened, Settled)),
    %% Whoever is closed is the same to a reader. Whoever seals the version again keeps their part.
    Ends = Ours#{holders := Keys#{Ana := {ends, maps:get(Ana, Keys)}}},
    {#{<<"value">> := Left}, [About | Rest]} = open_frame(Ends, 0, Row),
    Ours = seal_carries(Ends),
    {#{<<"value">> := Value}, Texts} = open_frame(Ours, 0, seal_frame(Ours, 0, Opened, seal_settled(Texts))),
    refused = try seal_frame(Ends, 0, Opened, Texts) of _ -> sealed catch error:_ -> refused end,
    %% Without the key of somebody, with the one of somebody else or with another number of it nothing opens.
    {_, Theirs} = maps:get(Ana, Keys),
    [refused(Ours#{holders := Other}, Row) || Other <- [#{}, maps:remove(Ana, Keys), Keys#{Ana := maps:get(Bob, Keys)}, Keys#{Ana := {1, Theirs}}]],
    refused(Seal, Row),
    %% Another version with the same people and the same sizes. No part and no head goes into the other one.
    [I, K, V, Second] = seal_frame(Ours, 0, Command, seal_texts(Command, Values)),
    Pieces = fun(<<Number, Size:24, Head:Size/binary, Parts/binary>>) ->
        {Sizes, _} = open_head(Ours, 0, [I, K, V, byte_size(Frame), Frame]),
        {Split, <<>>} = lists:mapfoldl(fun({_, _, Own}, Bytes) -> <<Part:Own/binary, More/binary>> = Bytes, {Part, More} end, Parts, Sizes),
        [<<Number, Size:24, Head/binary>> | Split]
    end,
    {First, Other} = {Pieces(Frame), Pieces(Second)},
    Frame = iolist_to_binary(First),
    [refused(Ours, [I, K, V, iolist_to_binary(lists:sublist(First, At - 1) ++ [lists:nth(At, Other)] ++ lists:nthtail(At, First))]) || At <- lists:seq(1, 5)],
    %% Two parts of one version in each other's place, and a part cut off.
    [One, Two, Three, Four, Five] = First,
    [refused(Ours, [I, K, V, iolist_to_binary(Mixed)]) || Mixed <- [[One, Three, Two, Four, Five], [One, Two, Three, Four], [One, Two, Three, Four, Five, Five]]],
    %% Whoever has the key of the service can write heads. The host refuses one that has two readings:
    %% a holder or a field twice, another order, two holders of one part, and no holder at all.
    Sealed = fun(Parts) -> try seal_frame(Ours, 0, Command, [About | Parts]) of _ -> sealed catch error:_ -> refused end end,
    sealed = Sealed(Laid),
    [Mine, Hers, His, Its] = Laid,
    [refused = Sealed(Parts) || Parts <- [[], [Mine, Mine], [Hers, Mine], [Mine, His, Hers], [Mine, Hers, setelement(2, His, [<<"name">>])], [setelement(2, Hers, [<<"name">>, <<"address">>])],
        [setelement(1, Hers, [Ana, Bob])], [setelement(1, Its, [seal_service()])], [setelement(1, Its, [<<3, 1:120>>])], [setelement(1, Its, [<<4, 1:128>>])]]],
    %% A head says of a part what is in it. With another name in the head the part does not open.
    [Renamed] = [setelement(2, Part, [<<"address">>, <<"email">>]) || {[Holder], _, _} = Part <- Laid, Holder =:= Ana],
    refused(Ours, seal_frame(Ours, 0, Command, [About, Mine, Renamed, His, Its])).

%% A list opens the head alone. It has no field of the program, and it knows the whole size.
heads() ->
    Seal = space(<<"shop">>),
    [I, K, 1, Frame] = seal_frame(Seal, 0, command(<<"one">>, 0, binary:copy(<<"x">>, 100000))),
    <<_, Size:24, _/binary>> = Frame,
    Start = binary:part(Frame, 0, 4 + Size),
    true = Size < 1000,
    {[{[], [<<"address">>, <<"total">>], _}], About} = open_head(Seal, 0, [I, K, 1, byte_size(Frame), Start]),
    #{<<"id">> := <<"request-one-0">>, <<"key">> := <<"one">>, <<"version">> := 0, <<"actor">> := <<"somebody">>, <<"kind">> := <<"order">>} =
        Said = json:decode(About),
    5 = map_size(Said),
    Refused = fun(Row) -> refused = try open_head(Seal, 0, Row) of _ -> opened catch error:_ -> refused end end,
    [Refused(Row) || Row <- [[I, K, 1, byte_size(Frame) - 1, Start], [I, K, 1, byte_size(Frame) + 1, Start], [I, K, 2, byte_size(Frame), Start],
        [K, I, 1, byte_size(Frame), Start], [I, K, 1, byte_size(Frame), binary:part(Start, 0, 3 + Size)]]].

%% The value of a program without a type can have any number of fields, so its head names none.
names() ->
    Seal = space(<<"shop">>),
    Command = (command(<<"one">>, 0))#{<<"value">> := #{integer_to_binary(N) => N || N <- lists:seq(1, 20000)}},
    [_, _, _, <<_, Named:24, _/binary>>] = Row = seal_frame(Seal, 0, Command),
    {Command, _} = open_frame(Seal, 0, Row),
    put(shape, <<"raw">>),
    [_, _, _, <<_, Size:24, _/binary>>] = Raw = seal_frame(Seal, 0, Command),
    {Command, _} = open_frame(Seal, 0, Raw),
    refused(Seal, Row),
    erase(shape),
    refused(Seal, Raw),
    true = Named > 100000 andalso Size < 1000.

%% Every single byte of a version counts, also those that only fill up its size.
bytes() ->
    Seal = space(<<"shop">>),
    [I, K, V, Frame] = seal_frame(Seal, 0, command(<<"one">>, 0)),
    [begin
        <<Before:At/binary, Byte, After/binary>> = Frame,
        refused(Seal, [I, K, V, <<Before/binary, (Byte bxor 1), After/binary>>])
    end || At <- lists:seq(0, byte_size(Frame) - 1)],
    [refused(Seal, [I, K, V, binary:part(Frame, 0, Size)]) || Size <- lists:seq(0, byte_size(Frame) - 1)],
    refused(Seal, [I, K, V, <<Frame/binary, 0>>]).

%% A length is rounded up by less than an eighth, and to 64 bytes at least.
sizes() ->
    [begin
        Rounded = iolist_size(seal_pad(<<0:(Size * 8)>>)),
        <<0:(Size * 8)>> = seal_unpad(iolist_to_binary(seal_pad(<<0:(Size * 8)>>))),
        true = Rounded >= Size + 4 andalso (Rounded =:= 64 orelse Rounded * 8 < (Size + 4) * 9)
    end || Size <- lists:seq(0, 5000)],
    Seal = space(<<"shop">>),
    Sizes = lists:usort([byte_size(lists:last(seal_frame(Seal, 0, command(<<"one">>, 0, binary:copy(<<"x">>, Size))))) || Size <- lists:seq(1, 400)]),
    true = length(Sizes) =< 24,
    %% The whole budget of a command fits, down to its last byte, and one byte more does not.
    Fill = fun(Size) -> command(<<"one">>, 0, binary:copy(<<"x">>, Size)) end,
    Most = ?MAX_FRAME - iolist_size(seal_texts(Fill(0))),
    [_, _, _, Frame] = Row = seal_frame(Seal, 0, Fill(Most)),
    {_, _} = open_frame(Seal, 0, Row),
    true = byte_size(Frame) =< ?MAX_SEALED,
    refused = try seal_frame(Seal, 0, Fill(Most + 1)) of _ -> sealed catch error:{badmatch, false} -> refused end.

%% A row of a small table opens as what it is and where it lies.
rows() ->
    Seal = space(<<"shop">>),
    Row = seal_row(Seal, <<"grant">>, [<<"record">>, <<"person">>], <<"text">>),
    <<"text">> = seal_row_open(Seal, <<"grant">>, [<<"record">>, <<"person">>], Row),
    105 = byte_size(Row),
    error = seal_row_open(Seal, <<"token">>, [<<"record">>, <<"person">>], Row),
    error = seal_row_open(Seal, <<"grant">>, [<<"person">>, <<"record">>], Row),
    error = seal_row_open(Seal#{scope := <<"other">>}, <<"grant">>, [<<"record">>, <<"person">>], Row),
    <<2, Rest/binary>> = Row,
    [error = seal_row_open(Seal, <<"grant">>, [<<"record">>, <<"person">>], Bad) || Bad <- [<<0, Rest/binary>>, <<1, Rest/binary>>, <<3, Rest/binary>>, <<2>>, <<>>, binary:part(Row, 0, 104)]].

%% Two different lists never give the same bytes, although joined they would.
readings() ->
    Lists = [[<<"a">>, <<>>, [<<"b">>]], [<<"a">>, <<"b">>, []], [<<"ab">>, <<>>, []], [<<"a">>, <<>>, <<"b">>], [<<"a">>, [<<>>, <<"b">>]],
             [<<>>], [[]], [], <<>>, [<<"a", 0>>, <<"b">>], [<<"a">>, <<0, "b">>], [[<<"a">>], <<"b">>], [<<"a">>, [<<"b">>]]],
    Bytes = [seal_bound(List) || List <- Lists],
    true = length(lists:usort(Bytes)) =:= length(Lists),
    <<$l, 2:64, $b, 1:64, "a", $l, 0:64>> = seal_bound([<<"a">>, []]),
    %% A number that needs more than one byte is no other one.
    [_, _, <<257:64>>, <<"b">>] = seal_place(#{scope => <<"shop">>}, <<"a">>, 257, [<<"b">>]).

%% The form of a request and the digest of one stand in every store, so these two values never
%% change. They were computed apart from this code.
forms() ->
    Ask = {operation, <<"pay">>, #{<<"b">> => [1, -2.5, <<"1">>, true, null], <<"a">> => #{}, <<"c">> => []}},
    <<"f76fb263be6de6bf72b4add4f3ee494abb95116bfe8971b72465b3f92209ae5e">> = binary:encode_hex(crypto:hash(sha256, seal_bound(seal_form(Ask))), lowercase),
    <<"ffa0d82896faa0dc58e4f5543868d6483a779aa7c95f8e8caff08d538ac0d299">> = seal_asked(<<0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, "fields">>, Ask),
    Values = [1, 1.0, <<"1">>, <<"i1">>, true, <<"true">>, null, none, [], [[]], #{}, [1, 2], [2, 1], [[1], 2], {1, 2}, [<<"a">>, 1], #{<<"a">> => 1},
              #{<<"a">> => <<"1">>}, #{<<"a">> => 1, <<"b">> => 2}, #{<<"a">> => 2, <<"b">> => 1}, 0.0, -0.0, 1 bsl 64, 0],
    true = length(lists:usort([seal_bound(seal_form(Value)) || Value <- Values])) =:= length(Values).

%% One place has one text in an address, and another place, list or row has another one.
same() ->
    Seal = space(<<"shop">>),
    [Place, Next, Other] = [seal_same(Seal, <<"position">>, Bound, Text) || {Bound, Text} <- [{[<<"a">>], <<1>>}, {[<<"a">>], <<2>>}, {[<<"b">>], <<1>>}]],
    Place = seal_same(Seal, <<"position">>, [<<"a">>], <<1>>),
    3 = length(lists:usort([binary:part(One, 1, 24) || One <- [Place, Next, Other]])),
    <<1>> = seal_same_open(Seal, <<"position">>, [<<"a">>], Place),
    error = seal_same_open(Seal, <<"position">>, [<<"b">>], Place).
