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
    versions(),
    parts(),
    heads(),
    names(),
    bytes(),
    sizes(),
    rows(),
    readings(),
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
    [{?SEALS, 1, Seals}, {?FINDS, 1, Finds}, {?REFERS, 1, Refers}] = Keys = seal_new(),
    3 = length(lists:usort([Seals, Finds, Refers])),
    [Mark, Sealed] = Row = seal_wrap(Root, Shop, <<"typed">>, Keys),
    {8, 152} = {byte_size(Mark), byte_size(Sealed)},
    Keys = seal_unwrap(Root, Shop, <<"typed">>, Row),
    Keys = seal_unwrap(Next, Shop, <<"typed">>, seal_wrap(Next, Shop, <<"typed">>, Keys)),
    other_root = seal_unwrap(Next, Shop, <<"typed">>, Row),
    other_root = seal_unwrap(Root, Desk, <<"typed">>, Row),
    closed = seal_unwrap(Root, Desk, <<"typed">>, [seal_mark(Root, Desk), Sealed]),
    closed = seal_unwrap(Root, Shop, <<"other">>, Row),
    [begin
        <<Before:At/binary, Byte, After/binary>> = Sealed,
        closed = seal_unwrap(Root, Shop, <<"typed">>, [Mark, <<Before/binary, (Byte bxor 1), After/binary>>])
    end || At <- lists:seq(0, byte_size(Sealed) - 1)],
    %% After a leak only the key for the references to people stays. A value of before does not open
    %% any more, and a service with the old keys has another proof.
    [{?SEALS, 2, NextSeals}, {?FINDS, 2, NextFinds}, {?REFERS, 1, Refers}] = Renewed = seal_renew(Keys),
    [{?SEALS, 1, _}, {?FINDS, 1, _}, {?REFERS, 1, Refers}] = seal_renew([{?SEALS, 255, Seals}, {?FINDS, 255, Finds}, {?REFERS, 1, Refers}]),
    5 = length(lists:usort([Seals, Finds, Refers, NextSeals, NextFinds])),
    [Before, After] = [seal_keys(Shop, <<"typed">>, Own) || Own <- [Keys, Renewed]],
    false = maps:get(proof, Before) =:= maps:get(proof, After),
    refused(After, seal_frame(Before, 0, command(<<"one">>, 0))),
    refused(Before, seal_frame(After, 0, command(<<"one">>, 0))),
    {1, 2, Refers, Refers} = {maps:get(number, Before), maps:get(number, After), maps:get(refers, Before), maps:get(refers, After)}.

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
    {Command, Texts} = open_frame(Seal, 0, Row),
    Texts = seal_texts(Command),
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
    refused(Seal, [Request, Entity, 1, <<1, Rest/binary>>]),
    [_, _, _, <<1, _/binary>> = First] = Old = seal_frame(Seal#{number := 1}, 0, Command),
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
        {[<<"address">>, <<"total">>], fun(_, _) -> [] end}]],
    {Command, _} = open_frame(Seal, 0, forged(Seal, Command, [<<"address">>, <<"total">>], fun(Size, Names) -> [[Size, [], Names]] end)).

forged(#{seals := Keys, number := Number} = Seal, Command, Names, Told) ->
    [I, K, V] = Row = seal_metadata(Seal, Command),
    [About, Fields] = seal_texts(Command),
    {Key, Nonce} = {maps:get(Number, Keys), random(24)},
    Part = seal_text(Key, random(24), seal_part(Seal, Number, 0, Row, Nonce, Names), seal_pad(Fields)),
    Parts = iolist_to_binary(json:encode(Told(byte_size(Part), Names))),
    Text = seal_pad([<<(byte_size(Parts)):32>>, Parts, About]),
    Size = iolist_size(Text) + 40,
    [I, K, V, <<Number, Size:24, (seal_text(Key, Nonce, seal_head(Seal, Number, 0, Row, Size), Text))/binary, Part/binary>>].

%% A list opens the head alone. It has no field of the program, and it knows the whole size.
heads() ->
    Seal = space(<<"shop">>),
    [I, K, 1, Frame] = seal_frame(Seal, 0, command(<<"one">>, 0, binary:copy(<<"x">>, 100000))),
    <<_, Size:24, _/binary>> = Frame,
    Start = binary:part(Frame, 0, 4 + Size),
    true = Size < 1000,
    {[<<"address">>, <<"total">>], About} = open_head(Seal, 0, [I, K, 1, byte_size(Frame), Start]),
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
    [error = seal_row_open(Seal, <<"grant">>, [<<"record">>, <<"person">>], Bad) || Bad <- [<<1, Rest/binary>>, <<3, Rest/binary>>, <<2>>, <<>>, binary:part(Row, 0, 104)]].

%% Two different lists never give the same bytes, although joined they would.
readings() ->
    Lists = [[<<"a">>, <<>>, [<<"b">>]], [<<"a">>, <<"b">>, []], [<<"ab">>, <<>>, []], [<<"a">>, <<>>, <<"b">>], [<<"a">>, [<<>>, <<"b">>]],
             [<<>>], [[]], [], <<>>, [<<"a", 0>>, <<"b">>], [<<"a">>, <<0, "b">>], [[<<"a">>], <<"b">>], [<<"a">>, [<<"b">>]]],
    Bytes = [iolist_to_binary(seal_bound(List)) || List <- Lists],
    true = length(lists:usort(Bytes)) =:= length(Lists).

%% One place has one text in an address, and another place, list or row has another one.
same() ->
    Seal = space(<<"shop">>),
    [Place, Next, Other] = [seal_same(Seal, <<"position">>, Bound, Text) || {Bound, Text} <- [{[<<"a">>], <<1>>}, {[<<"a">>], <<2>>}, {[<<"b">>], <<1>>}]],
    Place = seal_same(Seal, <<"position">>, [<<"a">>], <<1>>),
    3 = length(lists:usort([binary:part(One, 1, 24) || One <- [Place, Next, Other]])),
    <<1>> = seal_same_open(Seal, <<"position">>, [<<"a">>], Place),
    error = seal_same_open(Seal, <<"position">>, [<<"b">>], Place).
