%% The values of definitions without parameters and effects. The first use has the value
%% computed once, and every later one reads it. The check of a program's modules refuses
%% persistent_term (apply.erl), because the host keeps its own terms there. So the Kit
%% trusts this module by name, and it reaches only keys of its own shape.
-module(aiv_value).
-export([kept/2]).

kept({aiv_value, Module, Name} = Key, Compute) when is_atom(Module), is_atom(Name) ->
    %% No atom of an Aiv program has a $.
    case persistent_term:get(Key, '$none') of
        '$none' -> first(Key, Compute, lock(Key), 2);
        Value -> Value
    end.

%% One process computes the value, and the others wait for its end. It is none of the
%% callers, because a service ends a request after a second. The work would then start
%% again in a caller with less time left. OTP frees the name when that process ends.
first(Key, Compute, Lock, Tries) ->
    waits(Lock),
    {Pid, Ref} = case whereis(Lock) of
        undefined ->
            %% The value still has to fit where the caller would have computed it.
            {_, Heap} = process_info(self(), max_heap_size),
            spawn_opt(fun() -> compute(Key, Compute, Lock) end, [monitor, {max_heap_size, Heap}]);
        Running ->
            needs_itself(Lock, []) andalso error({needs_itself, element(2, Key), element(3, Key)}),
            {Running, monitor(process, Running)}
    end,
    Why = receive {'DOWN', Ref, process, Pid, Reason} -> Reason end,
    waits(none),
    case persistent_term:get(Key, '$none') of
        '$none' -> again(Why, Key, Compute, Lock, Tries);
        Value -> Value
    end.

again({aiv_value, Class, Reason, Stack}, _, _, _, _) -> erlang:raise(Class, Reason, Stack);
%% Another process has the lock, or it was gone before this one could wait for it.
again(Why, Key, Compute, Lock, Tries) when Why =:= normal; Why =:= noproc ->
    first(Key, Compute, Lock, Tries);
%% Something ended the computation, such as the heap limit of the caller that began it.
again(_, Key, Compute, Lock, Tries) when Tries > 1 -> first(Key, Compute, Lock, Tries - 1);
again(Why, _, _, _, _) -> exit(Why).

compute(Key, Compute, Lock) ->
    Won = try register(Lock, self()) catch error:badarg -> false end,
    %% An earlier holder of the lock stored its value before it gave up the name.
    case Won andalso persistent_term:get(Key, '$none') of
        '$none' ->
            put(aiv_value, none),
            try Compute() of
                Value -> persistent_term:put(Key, Value)
            catch Class:Reason:Stack -> exit({aiv_value, Class, Reason, Stack})
            end;
        _ -> ok
    end.

%% A module name can be too long to be a part of another atom.
lock(Key) ->
    Digest = binary:encode_hex(erlang:md5(term_to_binary(Key))),
    binary_to_atom(<<"aiv_value ", Digest/binary>>).

%% Only a process that computes a value can keep others waiting. It says what it waits for.
waits(Lock) ->
    get(aiv_value) =:= undefined orelse put(aiv_value, Lock).

%% Two values that need each other would wait for ever. The last one that says what it waits
%% for finds itself at the end of the chain.
needs_itself(Lock, Seen) ->
    case whereis(Lock) of
        undefined -> false;
        Pid when Pid =:= self() -> true;
        Pid ->
            case process_info(Pid, {dictionary, aiv_value}) of
                {_, Next} when is_atom(Next), Next =/= undefined, Next =/= none ->
                    not lists:member(Next, Seen) andalso needs_itself(Next, [Next | Seen]);
                _ -> false
            end
    end.
