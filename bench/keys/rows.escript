#!/usr/bin/env escript
%%! +S 2:2 +A 1
-mode(compile).
-define(MAX_FRAME, 1048576).
-include("../../packages/server/seal.hrl").

%% Write the rows of a large namespace for COPY, sealed as the service seals them.
%% `aivk audit --deep` opens every one, so a difference from the host would show.
%% Usage: rows.escript NAMESPACE SHAPE RECORDS GRANTS PEOPLE BYTES DIRECTORY, with the key in AIV_TASKS_KEY.
aiv_shape() -> error(shape).
parse(_) -> error(parse).

main([Ns, Shape, Records, Grants, People, Bytes, Dir]) ->
    Notes = binary:copy(<<"n">>, list_to_integer(Bytes)),
    Seal = seal_keys(iolist_to_binary(["postgres", Ns]),
                     {<<"aes-256-gcm">>, <<"v1">>, "AIV_TASKS_KEY", undefined}, list_to_binary(Shape)),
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
        {Entity, Person} = {seal_index(Seal, <<"entity">>, key(Record)), person(Seal, Who)},
        More(Entity, Person, Role, Kind, key(Record), name(Who), Owner)
    end,
    Rows("grants", G, fun(N) -> Grant(N, <<"grant">>, fun(Entity, Person, Role, Kind, Key, Name, _) ->
        line([x(Entity), x(Person), integer_to_binary(Role), integer_to_binary(N + 1),
              x(sealed(Seal, Kind, [Entity, Person, Role], Key, Name))])
    end) end),
    Rows("grant_history", G, fun(N) -> Grant(N, <<"history">>, fun(Entity, Person, Role, Kind, Key, Name, Owner) ->
        Actor = person(Seal, Owner),
        line([<<"now">>, x(Entity), x(Person), integer_to_binary(Role), x(Actor),
              x(sealed(Seal, Kind, [Entity, Person, Role, Actor], Key, <<Name/binary, 0, (name(Owner))/binary>>))])
    end) end),
    Rows("ledger", R, fun(N) ->
        Command = #{<<"id">> => hex(crypto:hash(sha256, key(N))), <<"key">> => key(N), <<"version">> => 0,
            <<"actor">> => hex(crypto:hash(sha256, name(N))),
            <<"value">> => #{<<"title">> => <<"Task">>, <<"status">> => <<"Open">>, <<"effort">> => 3, <<"notes">> => Notes}},
        [Request, Entity, 1, Frame] = seal_frame(Seal, 0, Command, iolist_to_binary(json:encode(Command))),
        line([x(Request), x(Entity), <<"1">>, x(Frame)])
    end).

name(N) -> <<"person-", (integer_to_binary(N))/binary>>.
key(N) -> <<(hex(crypto:hash(sha256, <<N:64>>)))/binary, ".01">>.
person(Seal, N) -> seal_index(Seal, <<"person">>, name(N)).
hex(Bytes) -> binary:encode_hex(Bytes, lowercase).
x(Bytes) -> [<<"\\\\x">>, hex(Bytes)].
line(Fields) -> [lists:join($\t, Fields), $\n].

sealed(#{context := Context} = Seal, Kind, Bound, First, Second) ->
    seal_original(Seal, iolist_to_binary([<<"aiv/people/1">>, 0, Kind, 0, Context, 0, Bound]),
                  <<(byte_size(First)):16, First/binary, Second/binary>>).
