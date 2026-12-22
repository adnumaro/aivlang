#!/usr/bin/env escript
%%! -noinput
-mode(compile).

%% Compute one pure application operation for the dispatcher. The dispatcher
%% starts this process without a credential, a database address or a key. The
%% file request holds the operation and its arguments. The file result is the
%% only answer. Never load the host, the client or the entry wrapper.
%% With module names after the program, load nothing. Print each module that
%% the dispatcher may not run, where the reason lies and the reason, and stop
%% with 1. Print nothing if there is none.
main([Program | Roots]) ->
    code:del_path("."),
    {ok, Sections} = escript:extract(Program, []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    Beams = maps:from_list([{list_to_atom(filename:rootname(Path)), Bytes}
        || {Path, Bytes} <- Files, filename:extension(Path) =:= ".beam",
           not lists:member(filename:rootname(Path), ["aiv_entry", "aiv_outbound"])]),
    case Roots of
        [] -> run(Beams);
        _ ->
            case [{Root, Module, Why} || Root <- Roots,
                      {Module, Why} <- lists:usort(element(2, reach([list_to_atom(Root)], Beams, #{}, [])))] of
                [] -> ok;
                Refused ->
                    [io:format("~s ~s ~s~n", [Root, Module, Why]) || {Root, Module, Why} <- Refused],
                    halt(1)
            end
    end.

run(Beams) ->
    {ok, Request} = file:read_file("request"),
    {Module, Function, Arguments} = binary_to_term(Request),
    %% A refused module is the program's own failure, like an operation that stops.
    case try reach([Module], Beams, #{}, []) catch _:_ -> refused end of
        {Loads, []} ->
            [{module, Name} = code:load_binary(Name, atom_to_list(Name) ++ ".beam", Bytes)
             || {Name, Bytes} <- maps:to_list(Loads)];
        _ -> halt(70)
    end,
    Parent = self(),
    Heap = #{size => 4000000, kill => true, error_logger => false},
    {Pid, Ref} = spawn_opt(fun() ->
        Parent ! {self(), apply(Module, Function, Arguments)}
    end, [monitor, {max_heap_size, Heap}]),
    %% An operation that fails or never returns is the program's own answer.
    receive
        {Pid, Result} -> ok = file:write_file("result", term_to_binary(Result), [exclusive]);
        {'DOWN', Ref, process, Pid, _} -> halt(70)
    after 1000 -> halt(70)
    end.

%% The compiler's purity check reads the source. This reads what it produced.
%% Follow the imports from the operation's module through the program. Every
%% module on the way may call the permitted functions and the other modules of
%% the program, and nothing else. A call whose target is computed, a message, a
%% reference to a function outside the module and code that runs while loading
%% have no entry in the import table, so the instructions are read as well.
reach([], _, Loads, Refused) -> {Loads, Refused};
reach([Module | Rest], Beams, Loads, Refused) when is_map_key(Module, Loads) ->
    reach(Rest, Beams, Loads, Refused);
reach([Module | Rest], Beams, Loads, Refused) when not is_map_key(Module, Beams) ->
    reach(Rest, Beams, Loads, [{Module, "is not a module of the program"} | Refused]);
reach([Module | Rest], Beams, Loads, Refused) ->
    Bytes = maps:get(Module, Beams),
    {ok, {Module, [{imports, Imports}]}} = beam_lib:chunks(Bytes, [imports]),
    {beam_file, Module, _, _, _, Functions} = beam_disasm:file(Bytes),
    Code = [Instruction || {function, _, _, _, Instructions} <- Functions, Instruction <- Instructions],
    Used = Imports ++ values(Code),
    Calls = [io_lib:format("calls ~s:~s/~b", [M, F, A])
             || {M, F, A} = Call <- Used, not is_map_key(M, Beams), not permitted(Call)],
    Hidden = [Why || Instruction <- Code, {Tag, Why} <- [
                  {apply, "calls a function that it computes"},
                  {apply_last, "calls a function that it computes"},
                  {send, "sends a message"},
                  {on_load, "runs code while it loads"}],
              Instruction =:= Tag orelse is_tuple(Instruction) andalso element(1, Instruction) =:= Tag],
    reach([M || {M, _, _} <- Used, is_map_key(M, Beams)] ++ Rest, Beams, Loads#{Module => Bytes},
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
permitted({Module, _, _}) ->
    lists:member(Module, [lists, maps, binary, string, unicode, math, re]).
