#!/usr/bin/env escript
%%! +S 2:2 +A 1
-mode(compile).
-compile(nowarn_unused_function).
-define(MAX_FRAME, 1048576).
-include("../../packages/server/seal.hrl").

%% Write the rows of a large namespace for COPY, sealed as the service seals them.
%% `aivk audit --deep` opens every one, so a difference from the host would show.
%% Usage: rows.escript NAMESPACE SHAPE KEYS KIND RECORDS GRANTS PEOPLE BYTES DIRECTORY, with the root key in the file
%% that AIV_KEY_FILE names.
%% KEYS is the row of the wrapped keys as MARK:SEALED, both in hex. KIND is the row of the kind of
%% record as NUMBER:HEX, or none with the people in a file.
aiv_shape() -> <<"typed">>.
stored(_) -> error(stored).

main([Ns, Shape, Keys, Kind, Records, Grants, People, Bytes, Dir]) ->
    Notes = binary:copy(<<"n">>, list_to_integer(Bytes)),
    {Scope, Own} = {seal_scope([<<"postgres">>, list_to_binary(Ns)]), list_to_binary(Shape)},
    Wrapped = [binary:decode_hex(list_to_binary(Hex)) || Hex <- string:split(Keys, ":")],
    #{people := Wraps, number := Now} = Seal = seal_keys(Scope, Own, seal_unwrap(seal_root(list_to_binary(Ns)), Scope, Own, Wrapped)),
    {Number, Tag} = case string:split(Kind, ":") of
        [_] -> {none, <<>>};
        [Text, "\\x" ++ Hex] ->
            N = list_to_integer(Text),
            <<Size:16, Named:Size/binary, _/binary>> =
                seal_row_open(Seal, <<"kind">>, [<<N:64>>], binary:decode_hex(list_to_binary(Hex))),
            {N, Named}
    end,
    %% The name under which the database knows a record.
    Whole = fun(N) -> case Number of none -> key(N); _ -> <<Tag/binary, 0, (key(N))/binary>> end end,
    [R, G, P] = [list_to_integer(N) || N <- [Records, Grants, People]],
    Rows = fun(Name, Count, Make) ->
        {ok, File} = file:open(filename:join(Dir, Name), [write, raw, binary, {delayed_write, 1 bsl 20, 1000}]),
        lists:foreach(fun(N) -> ok = file:write(File, Make(N)) end, lists:seq(0, Count - 1)),
        ok = file:close(File)
    end,
    Number =:= none orelse Rows("keys", P, fun(N) ->
        Holder = seal_person(person(N)),
        line([x(Holder), x(<<>>), x(seal_keep(Wraps, Holder, lists:keyreplace(?SEALS, 1, seal_somebody(Seal, name(N)), {?SEALS, Now, secret(N)}))), x(seal_index(Seal, <<"person">>, name(N)))])
    end),
    Rows("tokens", P, fun(N) ->
        Digest = hex(crypto:hash(sha256, integer_to_binary(N))),
        Token = crypto:hash(sha256, seal_index(Seal, <<"token">>, Digest)),
        Person = person(N),
        line([x(Token), x(Person), x(seal_row(Seal, <<"token">>, [Token, Person], Digest))])
    end),
    %% Ten people on each record, and the first one owns it.
    Grant = fun(N, Kind, More) ->
        {Record, Place} = {N div 10, N rem 10},
        Role = case Place of 0 -> 3; _ -> 1 end,
        {Who, Owner} = {(Record * 7 + Place) rem P, (Record * 7) rem P},
        More(seal_index(Seal, <<"entity">>, Whole(Record)), person(Who), Role, Kind, Whole(Record), person(Owner))
    end,
    Number =:= none orelse Rows("records", max(R, G div 10), fun(N) ->
        Entity = seal_index(Seal, <<"entity">>, Whole(N)),
        line([x(Entity), integer_to_binary(Number), x(<<>>), <<"{}">>, integer_to_binary(N + 1), <<"t">>, x(<<>>),
              x(sealed(Seal, <<"record">>, [Entity, <<Number:64>>, <<1>>, <<>>, []], Whole(N), <<>>))])
    end),
    Rows("grants", G, fun(N) -> Grant(N, <<"grant">>, fun(Entity, Person, Role, Kind, Key, _) ->
        line([x(Entity), x(Person), integer_to_binary(Number), x(<<>>), integer_to_binary(Role), integer_to_binary(N + 1),
              x(seal_row(Seal, Kind, [Entity, Person, <<Role:64>>, <<Number:64>>, <<>>], Key))])
    end) end),
    %% PostgreSQL keeps a time as microseconds since 2000, and so does the seal of a change.
    Time = erlang:system_time(microsecond),
    [Day, At] = [calendar:system_time_to_rfc3339(Time, [{unit, microsecond}, {offset, "Z"}]), <<(Time - 946684800000000):64>>],
    Rows("grant_history", G, fun(N) -> Grant(N, <<"history">>, fun(Entity, Person, Role, Kind, Key, Actor) ->
        line([Day, x(Entity), x(Person), integer_to_binary(Role), x(Actor),
              x(seal_row(Seal, Kind, [At, Entity, Person, <<Role:64>>, Actor], Key))])
    end) end),
    Rows("ledger", R, fun(N) ->
        Actor = hex(crypto:hash(sha256, name(N))),
        More = case Number of none -> #{}; _ -> #{<<"kind">> => Tag, <<"made">> => [Actor, 0], <<"asked">> => Actor, <<"seen">> => [0, 1, 1, 1]} end,
        Value = #{<<"title">> => <<"Task">>, <<"status">> => <<"Open">>, <<"effort">> => 3, <<"notes">> => Notes},
        Command = More#{<<"id">> => hex(crypto:hash(sha256, key(N))), <<"key">> => key(N), <<"version">> => 0,
            <<"actor">> => Actor, <<"value">> => Value},
        %% A task goes with its owner, so their key lies over all of it.
        {Keyed, Texts} = case Number of
            none -> {Seal, seal_texts(Command)};
            _ ->
                [Owner] = Holders = [seal_person(person((N * 7) rem P))],
                {Seal#{holders => #{Owner => {Now, seal_key(secret((N * 7) rem P))}}}, seal_texts(Command, [{Holders, Value}])}
        end,
        [Request, Entity, 1, Frame] = seal_frame(Keyed, 0, Command, Texts),
        line([x(Request), x(Entity), <<"1">>, x(Frame)])
    end).

name(N) -> <<"person-", (integer_to_binary(N))/binary>>.
key(N) -> <<Key:32/binary, _/binary>> = hex(crypto:hash(sha256, <<N:64>>)), Key.
%% A service takes 16 random bytes. These are the same in each table.
person(N) -> <<Person:16/binary, _/binary>> = crypto:hash(sha256, name(N)), Person.
secret(N) -> crypto:hash(sha256, <<"key", N:64>>).
hex(Bytes) -> binary:encode_hex(Bytes, lowercase).
x(Bytes) -> [<<"\\\\x">>, hex(Bytes)].
line(Fields) -> [lists:join($\t, Fields), $\n].

sealed(Seal, Kind, Bound, First, Second) ->
    seal_row(Seal, Kind, Bound, <<(byte_size(First)):16, First/binary, Second/binary>>).
