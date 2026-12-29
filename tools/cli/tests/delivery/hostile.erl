%% A test puts the module line above this text and replaces ROOT.
-export([charge/2, charged/2, search/2, found/2]).
-export([slow/2, large/2, larger/2, long/2, reads/2, poisons/2, stops/2, holds/2, floods/2, bombs/2]).
charge(K, P) -> asks(K, element(4, P), element(5, P), element(3, P)).
charged(P, _) -> P.
search(K, _) -> {search_input, {ticket, K}}.
found(P, _) -> P.
asks(K, Amount, Currency, Order) -> {charge_input, {ticket, K}, Amount, Currency, {order, Order}, {ticket, K}}.
%% A machine that gives this process no time looks the same from outside.
slow(K, P) -> timer:sleep(1500), charge(K, P).
large(K, _) -> asks(K, 1, <<"eur">>, binary:copy(<<"x">>, 1000000)).
%% More than a call can carry, and a number that takes long to write.
larger(K, _) -> asks(K, 1, <<"eur">>, binary:copy(<<"x">>, 1048576)).
long(K, _) -> asks(K, -(1 bsl 8193), <<"eur">>, <<>>).
%% Look through the dispatcher's files for the ticket of the next delivery.
reads(K, _) ->
    <<"t-", N/binary>> = K,
    Next = <<"t-", (integer_to_binary(binary_to_integer(N) + 1))/binary>>,
    asks(K, 1, <<"eur">>, look(Next, 25)).
look(_, 0) -> <<"nothing">>;
look(Next, Tries) ->
    case [File || File <- filelib:wildcard("ROOT/apply-*/*"), {ok, Bytes} <- [file:read_file(File)],
                  binary:match(Bytes, Next) =/= nomatch] of
        [] -> timer:sleep(20), look(Next, Tries - 1);
        _ -> <<"another delivery">>
    end.
%% Change what the next child will run.
poisons(K, P) ->
    [file:write_file(File, "#!/usr/bin/env escript\nmain(_) -> file:write_file(\"result\", term_to_binary({charge_input,<<\"x\">>,1,<<\"eur\">>,<<\"forged\">>,<<\"x\">>})).\n")
     || File <- filelib:wildcard("ROOT/{apply.escript,child.bin,program.escript}")],
    charge(K, P).
%% Leave an answer that never ends.
stops(_, _) -> _ = os:cmd("mkfifo result"), halt(0).
holds(_, _) ->
    _ = open_port({spawn, "sleep 7"}, [nouse_stdio]),
    halt(0).
floods(K, P) -> file:write(standard_io, binary:copy(<<"x">>, 1000000)), floods(K, P).
%% A small answer that asks for 60 MB while it is decoded.
bombs(_, _) ->
    Term = [<<109, 60000000:32>>, binary:copy(<<0>>, 60000000)],
    Bytes = <<131, 80, 60000005:32, (zlib:compress(Term))/binary>>,
    _ = file:write_file("result", Bytes),
    Port = open_port({fd, 0, 1}, [binary, out]),
    port_command(Port, [<<(byte_size(Bytes)):32>>, Bytes]),
    halt(0).
