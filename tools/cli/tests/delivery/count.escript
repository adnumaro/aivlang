#!/usr/bin/env escript
%%! -noinput
-mode(compile).

%% Walk one ledger with the dispatcher's own counter, without a database. Two
%% sequences take turns on record r. Print the uses of the call after each
%% revision, then which answers may lead on.
main([Host]) ->
    {ok, M, Beam} = compile:file(Host, [binary, export_all, nowarn_export_all]),
    {module, M} = code:load_binary(M, Host, Beam),
    After = fun(Ticket, Kind) -> M:delivery_id(Ticket, Kind) end,
    Revisions = [
        {<<"r">>, <<"person-1">>, <<"t1">>},
        {<<"r">>, <<"person-2">>, <<"t2">>},
        {<<"r">>, After(<<"t1">>, answered), <<"t3">>},
        {<<"r">>, After(<<"t2">>, answered), <<"t4">>},
        {<<"r">>, After(<<"t3">>, lookup), <<"t5">>},
        {<<"r">>, After(<<"t4">>, refused), <<"t6">>},
        %% Neither a note nor a person goes on from an earlier request.
        {<<"r">>, After(<<"t6">>, unknown), <<"t7">>},
        {<<"r">>, <<"person-3">>, <<"t8">>},
        %% A person's revision with the id of a conclusion comes without one.
        {<<"r">>, none, <<"t10">>},
        %% Another record has nothing to do with the tickets of this one.
        {<<"s">>, After(<<"t8">>, answered), <<"t9">>}
    ],
    Counts = [maps:values(binary_to_term(M:delivery_steps(Record, Id, Ticket, <<"Pending">>)))
              || {Record, Id, Ticket} <- Revisions],
    io:format("~0p~n", [lists:append(Counts)]),
    %% The request is revision 4. The record is at the second number, and the
    %% note that its outcome is unknown at the third.
    io:format("~0p~n", [[M:delivery_follows({4, steps}, Now, Note)
                         || {Now, Note} <- [{4, none}, {5, 5}, {5, none}, {6, 5}, {6, 6}]]]).
