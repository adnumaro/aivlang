#!/usr/bin/env escript
%%! +S 2:2 +A 1
-mode(compile).
-define(MAX_FRAME, 1048576).
-include("../../packages/server/seal.hrl").

%% Write the rows of a large namespace for COPY, sealed as the service seals them.
%% `aivk audit --deep` opens every one, so a difference from the host would show.
%% Usage: rows.escript NAMESPACE SHAPE KIND RECORDS GRANTS PEOPLE BYTES DIRECTORY, with the key in AIV_TASKS_KEY.
%% KIND is the row of the kind of record as NUMBER:HEX, or none with the people in a file.
aiv_shape() -> error(shape).
parse(_) -> error(parse).

main([Ns, Shape, Kind, Records, Grants, People, Bytes, Dir]) ->
    Notes = binary:copy(<<"n">>, list_to_integer(Bytes)),
    Seal = seal_keys(iolist_to_binary(["postgres", Ns]),
                     {<<"aes-256-gcm">>, <<"v1">>, "AIV_TASKS_KEY", undefined}, list_to_binary(Shape)),
    {Number, Tag} = case string:split(Kind, ":") of
        [_] -> {none, <<>>};
        [Text, "\\x" ++ Hex] ->
            Own = list_to_integer(Text),
            {Own, opened(Seal, <<"kind">>, <<Own:64/signed>>, binary:decode_hex(list_to_binary(Hex)))}
    end,
    %% The name under which the database knows a record.
    Whole = fun(N) -> case Number of none -> key(N); _ -> <<Tag/binary, 0, (key(N))/binary>> end end,
    [R, G, P] = [list_to_integer(N) || N <- [Records, Grants, People]],
    Rows = fun(Name, Count, Make) ->
        {ok, File} = file:open(filename:join(Dir, Name), [write, raw, binary, {delayed_write, 1 bsl 20, 1000}]),
        lists:foreach(fun(N) -> ok = file:write(File, Make(N)) end, lists:seq(0, Count - 1)),
        ok = file:close(File)
    end,
    Rows("tokens", P, fun(N) ->
        Digest = hex(crypto:hash(sha256, integer_to_binary(N))),
        Token = crypto:hash(sha256, seal_index(Seal, <<"token">>, Digest)),
        Person = person(Seal, N),
        line([x(Token), x(Person), x(sealed(Seal, <<"token">>, [Token, Person], Digest, name(N)))])
    end),
    %% Ten people on each record, and the first one owns it.
    Grant = fun(N, Kind, More) ->
        {Record, Place} = {N div 10, N rem 10},
        Role = case Place of 0 -> 3; _ -> 1 end,
        {Who, Owner} = {(Record * 7 + Place) rem P, (Record * 7) rem P},
        {Entity, Person} = {seal_index(Seal, <<"entity">>, Whole(Record)), person(Seal, Who)},
        More(Entity, Person, Role, Kind, Whole(Record), name(Who), Owner)
    end,
    Number =:= none orelse Rows("records", max(R, G div 10), fun(N) ->
        Entity = seal_index(Seal, <<"entity">>, Whole(N)),
        line([x(Entity), integer_to_binary(Number), x(<<>>), <<"{}">>, integer_to_binary(N + 1), <<"t">>, x(<<>>),
              x(sealed(Seal, <<"record">>, [Entity, <<Number:64>>, 1, <<>>, 0, []], Whole(N), <<>>))])
    end),
    Rows("grants", G, fun(N) -> Grant(N, <<"grant">>, fun(Entity, Person, Role, Kind, Key, Name, _) ->
        line([x(Entity), x(Person), integer_to_binary(Number), x(<<>>), integer_to_binary(Role), integer_to_binary(N + 1),
              x(sealed(Seal, Kind, [Entity, Person, Role, <<Number:64>>, <<>>], Key, Name))])
    end) end),
    Rows("grant_history", G, fun(N) -> Grant(N, <<"history">>, fun(Entity, Person, Role, Kind, Key, Name, Owner) ->
        Actor = person(Seal, Owner),
        line([<<"now">>, x(Entity), x(Person), integer_to_binary(Role), x(Actor),
              x(sealed(Seal, Kind, [Entity, Person, Role, Actor], Key, <<Name/binary, 0, (name(Owner))/binary>>))])
    end) end),
    Rows("ledger", R, fun(N) ->
        Actor = hex(crypto:hash(sha256, name(N))),
        More = case Number of none -> #{}; _ -> #{<<"kind">> => Tag, <<"made">> => [Actor, 0], <<"asked">> => Actor} end,
        Command = More#{<<"id">> => hex(crypto:hash(sha256, key(N))), <<"key">> => key(N), <<"version">> => 0,
            <<"actor">> => Actor,
            <<"value">> => #{<<"title">> => <<"Task">>, <<"status">> => <<"Open">>, <<"effort">> => 3, <<"notes">> => Notes}},
        [Request, Entity, 1, Frame] = seal_frame(Seal, 0, Command, iolist_to_binary(json:encode(Command))),
        line([x(Request), x(Entity), <<"1">>, x(Frame)])
    end).

name(N) -> <<"person-", (integer_to_binary(N))/binary>>.
key(N) -> <<Key:32/binary, _/binary>> = hex(crypto:hash(sha256, <<N:64>>)), Key.
person(Seal, N) -> seal_index(Seal, <<"person">>, name(N)).
hex(Bytes) -> binary:encode_hex(Bytes, lowercase).
x(Bytes) -> [<<"\\\\x">>, hex(Bytes)].
line(Fields) -> [lists:join($\t, Fields), $\n].

opened(#{context := Context, algorithm := Cipher, data := Key}, Kind, Bound, <<Nonce:12/binary, Tag:16/binary, Body/binary>>) ->
    AAD = iolist_to_binary([<<"aiv/people/1">>, 0, Kind, 0, Context, 0, Bound]),
    <<Size:16, First:Size/binary, _/binary>> = crypto:crypto_one_time_aead(Cipher, Key, Nonce, Body, AAD, Tag, false),
    First.

sealed(#{context := Context} = Seal, Kind, Bound, First, Second) ->
    seal_original(Seal, iolist_to_binary([<<"aiv/people/1">>, 0, Kind, 0, Context, 0, Bound]),
                  <<(byte_size(First)):16, First/binary, Second/binary>>).
