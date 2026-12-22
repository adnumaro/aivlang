#!/usr/bin/env escript
%%! -noinput
-mode(compile).
-compile(nowarn_unused_function).

%% Ask the dispatcher's own code to run one operation of the packaged program.
%% The test appends that code unchanged. This process still holds every
%% variable that the test set, which is more than a dispatcher keeps.
main([Function]) ->
    Payment = {payment, pending, <<"o-1">>, 1200, <<"eur">>, <<>>, <<>>},
    Check = fun(Input) ->
        delivery_input(charge_input, [string, int, string, string, string], Input)
    end,
    Result = delivery_apply({'aivapp@@adapter', list_to_atom(Function)}, [<<"t-1">>, Payment], Check),
    io:format("~0p~n", [Result]).
