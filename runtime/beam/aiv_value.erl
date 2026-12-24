%% The values of definitions without parameters and effects. The first use computes
%% the value, and every later one reads it. The check of a program's modules refuses
%% persistent_term (apply.erl), because the host keeps its own terms there. So the Kit
%% trusts this module by name, and it reaches only keys of its own shape.
-module(aiv_value).
-export([kept/2]).

kept({aiv_value, Module, Name} = Key, Compute) when is_atom(Module), is_atom(Name) ->
    %% No atom of an Aiv program has a $.
    case persistent_term:get(Key, '$none') of
        '$none' ->
            %% Processes that arrive together each compute the value. An equal one
            %% replaces nothing. Read it back, so that all of them share one term.
            ok = persistent_term:put(Key, Compute()),
            persistent_term:get(Key);
        Value -> Value
    end.
