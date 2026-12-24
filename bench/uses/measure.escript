#!/usr/bin/env escript
%% Run by run.sh in a folder with one folder for each program: the Erlang of its own modules
%% in erl/, and the built program.
-mode(compile).

main(Asked) ->
    ok = io:setopts([{encoding, unicode}]),
    Parts = [{"cost", fun cost/0}, {"hash", fun hash/0}, {"memory", fun memory/0},
             {"request", fun request/0}, {"repeats", fun repeats/0}, {"places", fun places/0}],
    io:format("OTP ~s, ~b schedulers~n", [erlang:system_info(otp_release), erlang:system_info(schedulers_online)]),
    [begin io:format("~n== ~s~n", [Name]), Part() end || {Name, Part} <- Parts, Asked =:= [] orelse lists:member(Name, Asked)].

%% ---- Programs with something added at the start of each function

%% The program with Add(Index, Arguments) before the body of each function, and the names.
load(Program, Options, Add) ->
    {ok, Files} = file:list_dir(filename:join(Program, "erl")),
    builtins(Program),
    Names = lists:append([begin
        {ok, Forms} = epp:parse_file(filename:join([Program, "erl", File]), []),
        {attribute, _, module, M} = lists:keyfind(module, 3, Forms),
        [{M, F, A} || {function, _, F, A, _} <- Forms]
    end || File <- lists:sort(Files)]),
    Index = maps:from_list(lists:zip(Names, lists:seq(1, length(Names)))),
    [begin
        {ok, Forms} = epp:parse_file(filename:join([Program, "erl", File]), []),
        {attribute, _, module, M} = lists:keyfind(module, 3, Forms),
        Changed = [changed(Form, M, Index, Add) || Form <- options(Forms, Options)],
        {ok, M, Beam} = compile:forms(Changed, [binary, return_errors, nowarn_unused_vars]),
        code:purge(M),
        {module, M} = code:load_binary(M, "", Beam)
    end || File <- Files],
    forget(),
    Names.

builtins(Program) ->
    [begin
        {ok, Sections} = escript:extract(File, []),
        {ok, Files} = zip:extract(proplists:get_value(archive, Sections), [memory]),
        [begin
            Module = list_to_atom(filename:basename(Name, ".beam")),
            code:purge(Module),
            {module, Module} = code:load_binary(Module, Name, Beam)
        end || {"aiv" ++ _ = Name, Beam} <- Files, not lists:prefix("aivapp@@", Name), Name =/= "aiv_entry.beam"]
    end || File <- [filename:join(Program, "program.escript")], filelib:is_file(File)].

%% The Kit lets the Erlang compiler put a short body in the place of a call. Take that away.
options(Forms, []) -> Forms;
options(Forms, [no_inline]) ->
    [case Form of
        {attribute, L, compile, All} when is_list(All) -> {attribute, L, compile, lists:delete(inline, All)};
        _ -> Form
    end || Form <- Forms].

changed({function, L, F, A, Clauses}, M, Index, Add) ->
    I = maps:get({M, F, A}, Index),
    {function, L, F, A, [begin
        Named = [case Arg of
            {var, At, '_'} -> {var, At, list_to_atom("Uses@" ++ integer_to_list(N))};
            _ -> Arg
        end || {N, Arg} <- lists:enumerate(Args)],
        {clause, C, Named, Guards, Add(I, Named, Body)}
    end || {clause, C, Args, Guards, Body} <- Clauses]};
changed(Form, _, _, _) -> Form.

forget() -> [persistent_term:erase(Key) || {{aiv_value, _, _} = Key, _} <- persistent_term:get()].

none() -> fun(_, _, Body) -> Body end.

call(M, F, Args) -> {call, 1, {remote, 1, {atom, 1, M}, {atom, 1, F}}, Args}.

reference() -> call(persistent_term, get, [{atom, 1, uses}]).

list(Args) -> lists:foldr(fun(Arg, Rest) -> {cons, 1, Arg, Rest} end, {nil, 1}, Args).

%% Each way of counting: how to load the program, and what to switch on and off.
variants() ->
    Bump = fun(Module) -> fun(I, _, Body) -> [call(Module, add, [reference(), {integer, 1, I}, {integer, 1, 1}]) | Body] end end,
    Nothing = {fun() -> ok end, fun() -> ok end},
    Trace = fun(What) ->
        Each = fun(On) -> [erlang:trace_pattern({M, '_', '_'}, On, [What]) || {M, _} <- code:all_loaded(), lists:prefix("aivapp@@", atom_to_list(M))] end,
        {fun() -> Each(true) end, fun() -> Each(false) end}
    end,
    [{plain, [], none(), Nothing, []},
     {not_inlined, [no_inline], none(), Nothing, []},
     {call_count, [], none(), Trace(call_count), []},
     {call_time, [], none(), Trace(call_time), [call]},
     {atomics, [], Bump(atomics), {fun() -> persistent_term:put(uses, atomics:new(2000, [])) end, fun() -> ok end}, []},
     {counters, [], Bump(counters), {fun() -> persistent_term:put(uses, counters:new(2000, [write_concurrency])) end, fun() -> ok end}, []}].

%% The best time in ns of a run of Work in each of P processes at once.
timed(P, Flags, Rounds, Work) ->
    lists:min([begin
        Parent = self(),
        Tracer = spawn(fun() -> receive stop -> ok end end),
        Pids = [spawn_link(fun() -> receive go -> Work(), Parent ! {self(), done} end end) || _ <- lists:seq(1, P)],
        [erlang:trace(Pid, true, [{tracer, Tracer} | Flags]) || Flags =/= [], Pid <- Pids],
        Start = erlang:monotonic_time(nanosecond),
        [Pid ! go || Pid <- Pids],
        [receive {Pid, done} -> ok end || Pid <- Pids],
        Time = erlang:monotonic_time(nanosecond) - Start,
        Tracer ! stop,
        Time
    end || _ <- lists:seq(1, Rounds)]).

%% Time of each variant for each piece of work, as {Name, [Best]}. Three passes, so that a
%% build beside the measurement does not meet one variant only.
compare(Program, P, Rounds, Works) ->
    Passes = [[begin
        load(Program, Options, Add),
        On(),
        Times = [begin Work(), timed(P, Flags, Rounds, Work) end || Work <- Works],
        Off(),
        {Name, Times}
    end || {Name, Options, Add, {On, Off}, Flags} <- variants()] || _ <- [1, 2, 3]],
    [{Name, [lists:min(Each) || Each <- columns([proplists:get_value(Name, Pass) || Pass <- Passes])],
            [lists:max(Each) || Each <- columns([proplists:get_value(Name, Pass) || Pass <- Passes])]}
     || {Name, _} <- hd(Passes)].

columns([[] | _]) -> [];
columns(Rows) -> [[hd(Row) || Row <- Rows] | columns([tl(Row) || Row <- Rows])].

%% ---- 1. The cost of counting one call

cost() ->
    ok = file:write_file("uses_loop.erl", "-module(uses_loop).\n-export([empty/1, step/1]).\n"
        "empty(0) -> ok; empty(N) -> empty(N - 1).\n"
        "step(0) -> ok; step(N) -> 'aivapp@@main':step(N), step(N - 1).\n"),
    {ok, uses_loop, Beam} = compile:file("uses_loop.erl", [binary]),
    {module, uses_loop} = code:load_binary(uses_loop, "", Beam),
    N = 1000000,
    [begin
        Empty = timed(P, [], 5, fun() -> uses_loop:empty(N) end) / N,
        io:format("~b process~s · ns for a small call, for a step of a loop, us for a dictionary of 200 fares (worst pass)~n", [P, case P of 1 -> ""; _ -> "es" end]),
        [io:format("  ~-12s ~7.1f ~7.1f ~7.2f   (~.1f ~.1f ~.2f)~n", [Name, A / N - Empty, B / N, C / 2000 / 1000, A1 / N - Empty, B1 / N, C1 / 2000 / 1000])
         || {Name, [A, B, C], [A1, B1, C1]} <- compare("cost", P, 5, [
                fun() -> uses_loop:step(N) end,
                fun() -> 'aivapp@@main':climb(N, 0) end,
                fun() -> [_ = 'aivapp@@main':fares(200) || _ <- lists:seq(1, 2000)] end])]
    end || P <- [1, erlang:system_info(schedulers_online)]].

%% ---- 2. The cost of a hash of the arguments

hash() ->
    Table = fun(N) -> maps:from_list([{I, I * 8} || I <- lists:seq(1, N)]) end,
    [begin
        N = 2000000 div max(1, erts_debug:flat_size(Term)) + 100,
        Loop = fun() -> [erlang:phash2(Term, 4294967296) || _ <- lists:seq(1, N)] end,
        Empty = fun() -> [Term || _ <- lists:seq(1, N)] end,
        io:format("  ~-42s ~10.1f ns~n", [What, (timed(1, [], 9, Loop) - timed(1, [], 9, Empty)) / N])
    end || {What, Term} <- [
        {"two integers", [7, 1000]}, {"an integer and a string of 20 bytes", [7, <<"abcdefghijklmnopqrst">>]},
        {"a record of 9 fields", [{task, 1, <<"Send the budget">>, 2, 20807, 2, true, <<>>, false}]},
        {"a dictionary of 100 entries", [Table(100)]}, {"a dictionary of 1,000 entries", [Table(1000)]},
        {"a list of 1,000 integers", [lists:seq(1, 1000)]}, {"the project of one vote in narrative", [narrative()]},
        {"300 tasks of savia", [tasks()]}]].

%% ---- Memory of call_time, which keeps its numbers for each process

memory() ->
    [begin
        {_, Options, Add, {On, Off}, Flags} = lists:keyfind(Name, 1, variants()),
        load("cost", Options, Add),
        On(),
        Tracer = spawn(fun() -> receive stop -> ok end end),
        [erlang:trace(new_processes, true, [{tracer, Tracer} | Flags]) || Flags =/= []],
        garbage_collect(),
        Before = erlang:memory(system),
        Parent = self(),
        P = 100000,
        Start = erlang:monotonic_time(millisecond),
        [begin
            Pids = [spawn(fun() -> 'aivapp@@main':fares(10), 'aivapp@@main':climb(10, 0), 'aivapp@@main':step(1), Parent ! done end) || _ <- lists:seq(1, 100)],
            [receive done -> ok end || _ <- Pids]
        end || _ <- lists:seq(1, P div 100)],
        Ran = erlang:monotonic_time(millisecond) - Start,
        timer:sleep(200),
        garbage_collect(),
        Kept = erlang:memory(system) - Before,
        {Read, Info} = timer:tc(fun() -> erlang:trace_info({'aivapp@@main', climb, 2}, Name) end),
        io:format("  ~-10s 100,000 short processes in ~b ms, then ~.1f MB more, ~b us to read one function, ~s~n",
            [Name, Ran, Kept / 1000000, Read, case Info of {_, L} when is_list(L) -> io_lib:format("~b rows", [length(L)]); {_, V} -> io_lib:format("~p", [V]) end]),
        [erlang:trace(new_processes, false, [all]) || Flags =/= []],
        Off(), Tracer ! stop
    end || Name <- [call_count, call_time]].

%% ---- Requests: the pure rules of the examples, called directly

bin(Prefix, I) -> iolist_to_binary([Prefix, integer_to_list(I)]).

%% A project at the limit of 64 items in each collection that `main` accepts.
narrative() ->
    Ids = lists:seq(1, 64),
    {project, <<"The lighthouse">>,
     [{sheet, bin("s", I), bin("Name ", I)} || I <- Ids],
     [{flow, bin("f", I), bin("Flow ", I)} || I <- Ids],
     [{node, bin("n", I), <<"f1">>, {ok, bin("s", I)}, bin("Line of the dialogue ", I)} || I <- Ids],
     [{connection, bin("c", I), <<"f1">>, bin("n", I), <<"out">>, bin("n", I rem 64 + 1), <<"in">>} || I <- Ids],
     [{scene, bin("e", I), bin("Scene ", I)} || I <- Ids],
     [{layer, bin("l", I), bin("e", I)} || I <- Ids],
     [{pin, bin("p", I), bin("e", I), bin("l", I), bin("s", I), <<"f1">>} || I <- Ids],
     []}.

tasks() ->
    [{task, I, bin("Task ", I), I rem 3 + 1, 20807 + I * 7 rem 30 - 5, I rem 3 + 1, I rem 4 =:= 0, bin("Notes ", I), I rem 5 =:= 0} || I <- lists:seq(1, 300)].

requests() ->
    Project = narrative(),
    Savia = 'aivapp@@app',
    Tasks = tasks(),
    [{"narrative", "one vote of project.main, 64 items in each list", fun() -> true = 'aivapp@@project':main(Project) end},
     {"savia", "app.update and app.view, 300 tasks", fun() ->
        Model = Savia:update(Savia:restore(Tasks, 301, 20807), {event, <<"star">>, 5, <<>>, 0, 0, 0, <<>>}),
        Savia:view(Model)
     end},
     {"prisma", "app.draw of one picture", fun() -> 'aivapp@@app':draw('aivapp@@app':start(1), 1200, 800) end},
     {"values", "prices.inside, named and passed", fun() ->
        forget(),
        P = 'aivapp@@shop@prices',
        {1001000, 1001000, 1001000} = {P:inside(), P:named(), P:passed()}
     end},
     {"slow", "price.sum, which builds its table at each use", fun() -> 'aivapp@@price':sum(8) end}].

request() ->
    Cores = erlang:system_info(schedulers_online),
    [begin
        load(Program, [], none()),
        Request(),
        {Once, _} = timer:tc(Request),
        Calls = calls(Program, Request),
        [begin
            %% A counter that all processes share makes a request up to a hundred times as slow.
            N = max(3, 40000 div max(1, Once) div P),
            Work = fun() -> [Request() || _ <- lists:seq(1, N)] end,
            Rows = compare(Program, P, 3, [Work]),
            {_, [Plain], _} = lists:keyfind(plain, 1, Rows),
            io:format("  ~ts · ~ts · ~b calls · ~.1f us in ~b process~s~n", [Program, What, Calls, Plain / N / 1000, P, case P of 1 -> ""; _ -> "es" end]),
            [io:format("    ~-12s ~9.1f us · ~5.1f % of it added (worst pass ~.1f us)~n",
                [Name, T / N / 1000, 100 * (T - Plain) / T, W / N / 1000]) || {Name, [T], [W]} <- Rows, Name =/= plain]
            end || P <- [1, Cores]]
    %% Each request of `values` erases what the program keeps, which stops every process.
    end || {Program, What, Request} <- requests(), Program =/= "values"].


%% Calls of the program's own functions in one request, as its source has them.
calls(Program, Request) ->
    Bump = fun(I, _, Body) -> [call(atomics, add, [reference(), {integer, 1, I}, {integer, 1, 1}]) | Body] end,
    Names = load(Program, [], Bump),
    Counts = atomics:new(2000, []),
    persistent_term:put(uses, Counts),
    Request(),
    lists:sum([atomics:get(Counts, I) || I <- lists:seq(1, length(Names))]).

%% ---- Repeated arguments

%% What runs at the start of each function with parameters, in the module uses_note.
note() ->
    "-module(uses_note).\n-export([exact/2, nth/2, zeros/2, burst/2, timed/3]).\n"
    "store(Row) -> ets:update_counter(uses_table, Row, 1, {Row, 0}).\n"
    "hash(Args) -> erlang:phash2(Args, 4294967296).\n"
    "exact(I, Args) -> store({I, hash(Args), hash([Args | 1])}).\n"
    "nth(I, Args) -> case atomics:add_get(persistent_term:get(uses), I, 1) rem 101 of 0 -> store({I, hash(Args)}); _ -> ok end.\n"
    "zeros(I, Args) -> case hash(Args) of H when H band 127 =:= 0 -> store({I, H}); _ -> ok end.\n"
    "burst(I, Args) -> case atomics:add_get(persistent_term:get(uses), I, 1) rem 6400 of N when N < 64 -> store({I, hash(Args)}); _ -> ok end.\n"
    %% The time of a call whose arguments were seen before, once for the outermost one and
    %% without the time of this function itself.
    "timed(I, Args, Body) ->\n"
    "  case get(inside) of\n"
    "    true -> Body();\n"
    "    _ ->\n"
    "      A = erlang:monotonic_time(),\n"
    "      New = ets:insert_new(uses_table, {{I, hash(Args), hash([Args | 1])}, 1}),\n"
    "      B = erlang:monotonic_time(),\n"
    "      atomics:add(persistent_term:get(uses), 2000, B - A),\n"
    "      case New of\n"
    "        true -> Body();\n"
    "        false ->\n"
    "          put(inside, true), C = erlang:monotonic_time(), Value = Body(), D = erlang:monotonic_time(), put(inside, false),\n"
    "          ets:update_counter(uses_again, I, [{2, 1}, {3, D - C}], {I, 0, 0}),\n"
    "          Value\n"
    "      end\n"
    "  end.\n".

repeats() ->
    ok = file:write_file("uses_note.erl", note()),
    {ok, uses_note, Beam} = compile:file("uses_note.erl", [binary]),
    {module, uses_note} = code:load_binary(uses_note, "", Beam),
    [repeats(Program, What, Request) || {Program, What, Request} <- requests()].

repeats(Program, What, Request) ->
    Note = fun(Way) -> fun(I, Args, Body) -> [call(uses_note, Way, [{integer, 1, I}, list(Args)]) || Args =/= []] ++ Body end end,
    load(Program, [], none()),
    Plain = lists:min([time(Request) || _ <- lists:seq(1, 9)]),
    io:format("  ~ts · ~ts · ~.1f us~n", [Program, What, Plain / 1000]),
    {Names, Exact, Slower} = noted(Program, Note(exact), Request, 1),
    Calls = lists:sum([C || {_, C, _} <- Exact]),
    Again = lists:sum([C - D || {_, C, D} <- Exact]),
    io:format("    every call   ~b calls with parameters, ~b repeat earlier arguments (~.1f %), ~.1f times as slow~n", [Calls, Again, 100 * Again / max(1, Calls), Slower / Plain]),
    Truth = [I || {I, C, D} <- Exact, C > D],
    [begin
        {_, Found, S} = noted(Program, Note(Way), Request, 1),
        %% The hashes of the same request are the same, so `zeros` finds nothing more later.
        Later = case Way of zeros -> Found; _ -> element(2, noted(Program, Note(Way), Request, 100)) end,
        Has = fun(Rows) -> length([I || {I, C, D} <- Rows, C > D, lists:member(I, Truth)]) end,
        io:format("    ~-12s finds ~b of ~b functions that repeat in one request, ~b after 100 requests, ~.2f times as slow~n", [Way, Has(Found), length(Truth), Has(Later), S / Plain])
    end || Way <- [nth, zeros, burst]],
    traced(Program, Request, Plain),
    %% What the repeated calls cost.
    load(Program, [], fun(_, [], Body) -> Body; (I, Args, Body) ->
        [call(uses_note, timed, [{integer, 1, I}, list(Args), {'fun', 1, {clauses, [{clause, 1, [], [], Body}]}}])] end),
    Table = ets:new(uses_table, [named_table, public, set]),
    Seen = ets:new(uses_again, [named_table, public, set]),
    Own = atomics:new(2000, []),
    persistent_term:put(uses, Own),
    Slow = time(Request),
    Whole = Slow - erlang:convert_time_unit(atomics:get(Own, 2000), native, nanosecond),
    Costs = lists:reverse(lists:keysort(3, [{I, N, erlang:convert_time_unit(T, native, nanosecond)} || {I, N, T} <- ets:tab2list(Seen)])),
    ets:delete(Table), ets:delete(Seen),
    io:format("    time in repeated calls: ~.1f % of the request, found by a run ~.1f times as slow~n",
        [100 * lists:sum([T || {_, _, T} <- Costs]) / Whole, Slow / Plain]),
    [begin
        {M, F, A} = lists:nth(I, Names),
        io:format("      ~5.1f %  ~s.~s/~b, ~b times~n", [100 * T / Whole, string:replace(lists:nthtail(8, atom_to_list(M)), "@", "/", all), F, A, N])
    end || {I, N, T} <- lists:sublist(Costs, 4)].

%% The same from OTP's own tracing: a message with the arguments of each call.
traced(Program, Request, Plain) when Program =:= "narrative"; Program =:= "values"; Program =:= "slow" ->
    load(Program, [], none()),
    All = [M || {M, _} <- code:all_loaded(), lists:prefix("aivapp@@", atom_to_list(M))],
    [erlang:trace_pattern({M, '_', '_'}, true, [local]) || M <- All],
    Tracer = spawn(fun Drop() -> receive stop -> ok; _ -> Drop() end end),
    Time = lists:min([begin
        {Pid, Ref} = spawn_monitor(fun() -> receive go -> ok end, exit({took, time(Request)}) end),
        erlang:trace(Pid, true, [call, set_on_spawn, {tracer, Tracer}]),
        Pid ! go,
        receive {'DOWN', Ref, process, Pid, {took, T}} -> T end
    end || _ <- [1, 2, 3, 4, 5]]),
    Tracer ! stop,
    [erlang:trace_pattern({M, '_', '_'}, false, [local]) || M <- All],
    io:format("    trace        a message for each call: ~.1f times as slow~n", [Time / Plain]);
%% The arguments are lists of hundreds of records. One message for each call would copy them.
traced(_, _, _) -> ok.

%% ---- The time of the functions that places.sh found, with everything that they call

places() ->
    [begin
        {_, _, Request} = lists:keyfind(Program, 1, requests()),
        load(Program, [], none()),
        Plain = lists:min([time(Request) || _ <- lists:seq(1, 9)]),
        Clock = fun() -> call(erlang, monotonic_time, []) end,
        Count = fun(At, By) -> call(atomics, add, [reference(), {integer, 1, At}, By]) end,
        [begin
            Names = load(Program, [], none()),
            [I] = [I || {I, {M, G, _}} <- lists:enumerate(Names), M =:= Module, G =:= F],
            load(Program, [], fun
                (At, _, Body) when At =:= I ->
                    [{match, 1, {var, 1, 'Uses@A'}, Clock()}, {match, 1, {var, 1, 'Uses@V'}, {block, 1, Body}},
                     Count(1, {op, 1, '-', Clock(), {var, 1, 'Uses@A'}}), Count(2, {integer, 1, 1}), {var, 1, 'Uses@V'}];
                (_, _, Body) -> Body
            end),
            Times = [begin
                Sum = atomics:new(2, []),
                persistent_term:put(uses, Sum),
                Request(),
                {erlang:convert_time_unit(atomics:get(Sum, 1), native, nanosecond), atomics:get(Sum, 2)}
            end || _ <- lists:seq(1, 9)],
            {Time, Calls} = lists:min(Times),
            io:format("  ~ts · ~s.~s · ~b calls · at most ~.1f % of the request~n",
                [Program, lists:nthtail(8, atom_to_list(Module)), F, Calls, 100 * Time / Plain])
        end || {Module, F} <- Functions]
    end || {Program, Functions} <- [
        {"prisma", [{'aivapp@@compose', rgb}, {'aivapp@@layout', bright}, {'aivapp@@compose', rule}, {'aivapp@@layout', caption}]},
        {"savia", [{'aivapp@@screen', starred_nav}]},
        {"slow", [{'aivapp@@price', fares}]}]].

time(Work) ->
    Start = erlang:monotonic_time(nanosecond),
    Work(),
    erlang:monotonic_time(nanosecond) - Start.

%% Calls and different arguments of each function, and the best time of a request.
noted(Program, Add, Request, Requests) ->
    Names = load(Program, [], Add),
    persistent_term:put(uses, atomics:new(2000, [])),
    Table = ets:new(uses_table, [named_table, public, set, {write_concurrency, auto}]),
    [Request() || _ <- lists:seq(1, Requests)],
    Rows = maps:to_list(lists:foldl(fun(Row, All) ->
        {Key, N} = Row,
        maps:update_with(element(1, Key), fun({C, D}) -> {C + N, D + 1} end, {N, 1}, All)
    end, #{}, ets:tab2list(Table))),
    Time = lists:min([time(Request) || _ <- lists:seq(1, 9)]),
    ets:delete(Table),
    {Names, [{I, C, D} || {I, {C, D}} <- Rows], Time}.
