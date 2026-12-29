#!/usr/bin/env escript
%%! -noinput
-mode(compile).

%% Run supplied cases on the compiled rule, then on each variant. A variant
%% lists the modules it replaces. The Kit appends the host's own record
%% decoder and encoder. Never invoke the entry wrapper.
main([]) ->
    code:del_path("."),
    {ok, Sections} = escript:extract("program.escript", []),
    {archive, Archive} = lists:keyfind(archive, 1, Sections),
    {ok, Files} = zip:extract(Archive, [memory]),
    %% A program with pages has their files beside its code.
    [load(list_to_atom(filename:rootname(Path)), Bytes) || {Path, Bytes} <- Files, filename:extension(Path) =:= ".beam"],
    %% A variant can keep a value where the program keeps none.
    lists:keymember("aiv_value.beam", 1, Files) orelse begin
        {ok, aiv_value, Values} = compile:file("aiv_value.erl", [binary]),
        load(aiv_value, Values)
    end,
    {ok, Request} = file:read_file("request.json"),
    Results = [operation(Run, Files) || Run <- json:decode(Request)],
    ok = file:write_file("results.json", json:encode(Results), [exclusive]).

load(Name, Bytes) ->
    code:purge(Name),
    {module, Name} = code:load_binary(Name, "", Bytes),
    %% A value that the other code computed is no answer of this one.
    [persistent_term:erase(Key) || {{aiv_value, _, _} = Key, _} <- persistent_term:get()],
    ok.

operation(#{<<"module">> := Module, <<"function">> := Function, <<"arguments">> := Arguments,
            <<"result">> := Result, <<"inputs">> := Inputs, <<"variants">> := Variants}, Files) ->
    M = binary_to_existing_atom(Module, utf8),
    F = binary_to_existing_atom(Function, utf8),
    Shapes = [shape(Text) || Text <- Arguments],
    true = erlang:function_exported(M, F, length(Shapes)),
    Type = shape(Result),
    Run = fun() -> run(fun(Input) -> answer(M, F, Shapes, Type, Input) end, Inputs) end,
    [Run() | [begin
        Changed = [begin
            {ok, Name, Beam} = compile:file(binary_to_list(File), [binary]),
            load(Name, Beam),
            Name
        end || File <- Variant],
        Answers = Run(),
        [begin
            {_, Original} = lists:keyfind(atom_to_list(Name) ++ ".beam", 1, Files),
            load(Name, Original)
        end || Name <- Changed],
        Answers
    end || Variant <- Variants]].

%% Only the checked declarations supply this text.
shape(Text) ->
    {ok, Tokens, _} = erl_scan:string(binary_to_list(Text) ++ "."),
    {ok, Shape} = erl_parse:parse_term(Tokens),
    Shape.

run(Answer, Inputs) ->
    Parent = self(),
    Heap = #{size => 1000000, kill => true, error_logger => false,
             include_shared_binaries => true},
    {Pid, Ref} = spawn_opt(fun() ->
        Parent ! {self(), [Answer(Input) || Input <- Inputs]}
    end, [monitor, {max_heap_size, Heap}]),
    wait(Pid, Ref).

%% Count work and not time. A busy machine must not fail a rule that ends.
wait(Pid, Ref) ->
    receive
        {Pid, Answers} -> erlang:demonitor(Ref, [flush]), Answers;
        {'DOWN', Ref, process, Pid, _} -> halt(70)
    after 100 ->
        case work(working(Pid)) of
            Work when Work > 400000000 -> halt(70);
            _ -> wait(Pid, Ref)
        end
    end.

%% The rule and the processes that compute a value for it. The rule does no work while it
%% waits for one of them.
working(Pid) ->
    Waits = case process_info(Pid, monitors) of {_, All} -> All; undefined -> [] end,
    [Pid | lists:append([working(Other) || {process, Other} <- Waits,
        process_info(Other, {dictionary, aiv_value}) =/= {{dictionary, aiv_value}, undefined}])].

work(Pids) ->
    lists:sum([Work || Pid <- Pids, {_, Work} <- [process_info(Pid, reductions)]]).

answer(M, F, Shapes, Type, Input) ->
    case arguments(Shapes, Input, 0, []) of
        {malformed, I} -> #{malformed => I};
        Args ->
            try #{value => outcome(Type, apply(M, F, Args))}
            catch
                %% A value did not fit in the memory of the rule.
                exit:killed -> halt(70);
                _:_ -> #{failed => true}
            end
    end.

%% The words of a refusal are for a person.
outcome({nullable, _}, {error, _}) -> null;
outcome(Type, Value) -> web_encode(Type, Value).

%% The records of a Dict, each under its key, as the host of a service gives them.
argument({dict, Key, Shape}, Values) when is_map(Values) ->
    #{decode_record(Key, Name) => {ok, decode_record(Shape, Value)} || Name := Value <- Values};
argument({dict, _, _}, _) -> throw(bad_record);
argument(Shape, Value) -> decode_record(Shape, Value).

arguments([], [], _, Args) -> lists:reverse(Args);
arguments([Shape | Shapes], [Value | Values], I, Args) ->
    try argument(Shape, Value) of
        Arg -> arguments(Shapes, Values, I + 1, [Arg | Args])
    catch throw:bad_record -> {malformed, I}
    end.

