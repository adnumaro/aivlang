-module(aiv_apply).
-export([main/1, shared/1]).

%% Answer one question of the dispatcher about the program, in a process that
%% starts without a credential, a database address or a key. This module, the
%% Kit's search, the program's compiled modules and the question arrive over one
%% pipe, and the answer leaves through it. No file takes part, so there is none to read,
%% replace or block. The host and the client are not in the program.
main(Port) ->
    code:del_path("."),
    [Kit, Beams, Question] = [receive {Port, {data, Bytes}} -> binary_to_term(Bytes) end || _ <- [kit, program, question]],
    [{module, Name} = code:load_binary(Name, atom_to_list(Name) ++ ".beam", Bytes) || {Name, Bytes} <- Kit],
    port_command(Port, term_to_binary(answer(Question, maps:from_list(Beams)))),
    halt(0).

%% Each module on the way from a root that the queue may not run, and why.
answer({check, Roots}, Beams) ->
    lines([{Root, Found} || Root <- Roots,
        Found <- try element(2, reach([Root], Beams, fun permitted/1, #{}, []))
                 catch _:_ -> [{Root, "cannot be read"}] end]);
answer({Module, Function, Arguments}, Beams) ->
    %% A refused module is the program's own failure, like an operation that stops.
    case try reach([Module], Beams, fun permitted/1, #{}, []) catch _:_ -> refused end of
        {Loads, []} ->
            [{module, Name} = code:load_binary(Name, atom_to_list(Name) ++ ".beam", Bytes)
             || {Name, Bytes} <- maps:to_list(Loads)];
        _ -> halt(70)
    end,
    Parent = self(),
    Heap = #{size => 4000000, kill => true, error_logger => false},
    {Before, _} = statistics(reductions),
    {Pid, Ref} = spawn_opt(fun() ->
        Parent ! {self(), apply(Module, Function, Arguments)}
    end, [monitor, {max_heap_size, Heap}]),
    finish(Pid, Ref, Before + 50000000).

%% A console program with outbound calls runs in the process that holds its
%% credential, and the entry of a transaction host in the one that holds the
%% storage key. The packager passes every module that the compiler generated and
%% packages none of them if this finds a reason. Such a program may act, but
%% only through what the Kit provides.
shared(Beams) ->
    {_, Refused} = reach(maps:keys(Beams), Beams, fun(Call) -> permitted(Call) orelse provided(Call) end, #{}, []),
    lines([{Module, Found} || {Module, _} = Found <- Refused]).

lines(Refused) ->
    iolist_to_binary([io_lib:format("~s ~s ~s~n", [Root, Module, Why])
        || {Root, {Module, Why}} <- lists:usort(Refused)]).

%% An operation that stops or never returns is the program's own answer. Count
%% the work that it did, not the time that passed. A busy machine can give it
%% no time at all, and that says nothing about the program. The dispatcher
%% bounds the time. The limit is about 25 times the work of decoding 1 MB of JSON.
%% A search of a pattern works in a process of its own, so count all of them.
%% Nothing else runs here.
finish(Pid, Ref, Limit) ->
    receive
        {Pid, Result} -> Result;
        {'DOWN', Ref, process, Pid, _} -> halt(70)
    after 10 ->
        case statistics(reductions) of
            {Work, _} when Work > Limit -> halt(70);
            _ -> finish(Pid, Ref, Limit)
        end
    end.

%% The compiler's purity check reads the source. This reads what it produced.
%% Follow the imports from the operation's module through the program. Every
%% module on the way may call the allowed functions and the other modules of
%% the program, and nothing else. A call whose target is computed, a message, a
%% reference to a function outside the module and code that runs while loading
%% have no entry in the import table, so the instructions are read as well.
reach([], _, _, Loads, Refused) -> {Loads, Refused};
%% The Kit brings these two itself and nothing checks them. Here they are strangers.
reach([Module | Rest], Beams, Allowed, Loads, Refused) when Module =:= aiv_search; Module =:= aiv_value ->
    reach(Rest, Beams, Allowed, Loads, [{Module, "has the name of a module of the Kit"} | Refused]);
reach([Module | Rest], Beams, Allowed, Loads, Refused) when is_map_key(Module, Loads) ->
    reach(Rest, Beams, Allowed, Loads, Refused);
reach([Module | Rest], Beams, Allowed, Loads, Refused) when not is_map_key(Module, Beams) ->
    reach(Rest, Beams, Allowed, Loads, [{Module, "is not a module of the program"} | Refused]);
reach([Module | Rest], Beams, Allowed, Loads, Refused) ->
    Bytes = maps:get(Module, Beams),
    {ok, {Module, [{imports, Imports}]}} = beam_lib:chunks(Bytes, [imports]),
    {beam_file, Module, _, _, _, Functions} = beam_disasm:file(Bytes),
    Code = [Instruction || {function, _, _, _, Instructions} <- Functions, Instruction <- Instructions],
    Used = Imports ++ values(Code),
    Calls = [io_lib:format("calls ~s:~s/~b", [M, F, A])
             || {M, F, A} = Call <- Used, not is_map_key(M, Beams), not Allowed(Call)],
    Hidden = [Why || Instruction <- Code, {Tag, Why} <- [
                  {apply, "calls a function that it computes"},
                  {apply_last, "calls a function that it computes"},
                  {send, "sends a message"},
                  {on_load, "runs code while it loads"}],
              Instruction =:= Tag orelse is_tuple(Instruction) andalso element(1, Instruction) =:= Tag],
    reach([M || {M, _, _} <- Used, is_map_key(M, Beams)] ++ Rest, Beams, Allowed, Loads#{Module => Bytes},
          [{Module, lists:flatten(Why)} || Why <- Calls ++ Hidden] ++ Refused).

%% A literal `fun M:F/A` has no entry in the import table. It counts as a call.
values(Term) when is_function(Term) ->
    [list_to_tuple([element(2, erlang:fun_info(Term, Item)) || Item <- [module, name, arity]])];
values([Head | Tail]) -> values(Head) ++ values(Tail);
values(Term) when is_tuple(Term) -> values(tuple_to_list(Term));
values(Term) when is_map(Term) -> values(maps:to_list(Term));
values(_) -> [].

%% What code without effects needs. No function here takes a module name,
%% builds an atom, a function or a term from data, or reaches a process, a
%% file or a port.
permitted({erlang, Name, Arity}) ->
    lists:member({Name, Arity}, [
        {'+',1},{'+',2},{'-',1},{'-',2},{'*',2},{'/',2},{'div',2},{'rem',2},
        {'band',2},{'bor',2},{'bxor',2},{'bsl',2},{'bsr',2},{'bnot',1},
        {'==',2},{'/=',2},{'=<',2},{'<',2},{'>=',2},{'>',2},{'=:=',2},{'=/=',2},
        {'and',2},{'or',2},{'xor',2},{'not',1},{'++',2},{'--',2},
        {abs,1},{ceil,1},{floor,1},{round,1},{trunc,1},{float,1},{min,2},{max,2},
        {is_atom,1},{is_binary,1},{is_bitstring,1},{is_boolean,1},{is_float,1},{is_function,1},
        {is_function,2},{is_integer,1},{is_list,1},{is_map,1},{is_map_key,2},{is_number,1},{is_tuple,1},
        {bit_size,1},{byte_size,1},{iolist_size,1},{length,1},{map_size,1},{size,1},{tuple_size,1},
        {element,2},{setelement,3},{hd,1},{tl,1},{map_get,2},{binary_part,2},{binary_part,3},{split_binary,2},
        {atom_to_binary,1},{atom_to_binary,2},{atom_to_list,1},{binary_to_float,1},{binary_to_integer,1},
        {binary_to_integer,2},{binary_to_list,1},{float_to_binary,1},{float_to_binary,2},{float_to_list,1},
        {float_to_list,2},{integer_to_binary,1},{integer_to_binary,2},{integer_to_list,1},{integer_to_list,2},
        {iolist_to_binary,1},{list_to_binary,1},{list_to_bitstring,1},{list_to_float,1},{list_to_integer,1},
        {list_to_tuple,1},{tuple_to_list,1},
        {error,1},{error,2},{throw,1},{raise,3},{get_module_info,1},{get_module_info,2}]);
%% It starts processes, and only for a search that ends with its caller.
permitted({aiv_search, run, 4}) -> true;
%% It reads and stores only the values that the program computes once.
permitted({aiv_value, kept, 2}) -> true;
permitted({Module, _, _}) ->
    lists:member(Module, [lists, maps, binary, string, unicode, math, re]).

%% How a program acts: the Kit's runtime, its bridge to pinned packages
%% and the approved calls. Only their names contain @. The other functions of
%% the client belong to the host.
provided({aiv_rt, Name, _}) -> not lists:member(Name, [observe_once, init, handle_call, handle_cast]);
provided({aiv_bridge, _, _}) -> true;
provided({aiv_outbound, Name, _}) -> lists:member($@, atom_to_list(Name));
provided(_) -> false.
