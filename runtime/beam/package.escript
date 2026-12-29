#!/usr/bin/env escript
%%! -noinput
-mode(compile).

%% The program of the judge or of the walk runs once, and what the optimizer needs is more than
%% it gives back there.
main(["once" | Holder]) -> main(Holder, [no_ssa_opt]);
%% The argument says how the program meets a secret while it runs.
main(Holder) -> main(Holder, []).

main(Holder, Options) ->
    %% Exclude the staging directory while resolving OTP module names.
    code:del_path("."),
    Roots = filelib:wildcard("*.beam"),
    link_builtins(lists:usort(lists:flatmap(fun imports/1, Roots)), [], Options),
    Files = lists:sort(filelib:wildcard("*.beam")),
    lists:foreach(fun(File) ->
        Name = list_to_atom(filename:rootname(File)),
        case code:which(Name) of
            non_existing -> ok;
            _ -> io:format(standard_error, "Module name reserved by OTP: ~s~n", [Name]), halt(1)
        end
    end, Files),
    ok = escript:create("program.escript",
        [shebang, {comment, "generated"}, {emu_args, "-escript main aiv_entry"},
         {archive, held(Holder, Files) ++ lists:sort(filelib:wildcard("AIV-LICENSE-*") ++ filelib:wildcard("static/*")), []}]).

held([], Files) -> Files;
%% A dispatcher's archive has the two host modules and nothing else. The runner
%% and the program become data that it passes on to another process, already
%% framed for that process's pipe.
held(["dispatch"], Files) ->
    {Host, Rest} = lists:partition(fun(File) ->
        lists:member(File, ["aiv_entry.beam", "aiv_outbound.beam"])
    end, Files),
    %% The two modules of the Kit that the child loads without a check go apart.
    {Kit, Program} = lists:partition(fun(File) ->
        lists:member(File, ["aiv_search.beam", "aiv_value.beam"])
    end, Rest),
    ok = file:write_file("child.bin", [[<<(byte_size(Part)):32>>, Part]
        || Part <- [checker(), term_to_binary(beams(Kit)), term_to_binary(beams(Program))]]),
    Host;
%% The program shares a process with a credential or a storage key. Package it
%% only if no module reaches past what the Kit provides. Only the modules named
%% here are the Kit's own or pinned by checksum. Every other one is checked,
%% whatever its name.
held(["shared"], Files) ->
    {module, aiv_apply} = code:load_binary(aiv_apply, "aiv_apply.erl", checker()),
    Trusted = ["aiv_entry", "aiv_outbound", "aiv_rt", "aiv_search", "aiv_value", "aiv_bridge", "gleam@string", "gleam_stdlib",
               "Elixir.Decimal", "Elixir.Decimal.Context", "Elixir.Process"],
    Checked = [File || File <- Files, not lists:member(filename:rootname(File), Trusted)],
    case aiv_apply:shared(maps:from_list(beams(Checked))) of
        <<>> -> Files;
        Why -> ok = file:write_file("refused", Why), halt(1)
    end.

checker() ->
    {ok, _, Beam} = compile:file("aiv_apply.erl", [binary, deterministic, report_errors]),
    Beam.

beams(Files) ->
    [{list_to_atom(filename:rootname(File)), element(2, {ok, _} = file:read_file(File))} || File <- Files].

%% External calls can bypass a generated wrapper. Follow the actual BEAM
%% imports so both direct and wrapped calls pull in the right dependencies.
imports(File) ->
    {ok, {_, [{imports, Calls}]}} = beam_lib:chunks(File, [imports]),
    [Call || {M, _, _} = Call <- Calls, builtin(atom_to_list(M))].

builtin("aiv_rt") -> true;
builtin("aiv_json") -> true;
builtin("aiv_search") -> true;
builtin("aiv_value") -> true;
builtin("aiv_outbound") -> true;
builtin("aiv@" ++ _) -> true;
builtin(_) -> false.

%% A later dependency can demand more exports from a module already linked,
%% e.g. an application using both dict directly and flow's internal dict calls.
link_builtins(Calls, Linked, Options) ->
    case lists:usort([M || {M, _, _} <- ordsets:subtract(Calls, Linked)]) of
        [] -> ok;
        Changed ->
            %% The largest one waits for the calls of the others, so that it is compiled once.
            Now = case Changed -- ['aiv@html'] of [] -> Changed; Others -> Others end,
            Compiled = [spawn_monitor(fun() ->
                exit({linked, compile_builtin(M, [{F, A} || {Target, F, A} <- Calls, Target =:= M], Options)})
            end) || M <- Now],
            More = lists:append([receive {'DOWN', Ref, process, _, Said} -> {linked, Found} = Said, Found end || {_, Ref} <- Compiled]),
            Done = [Call || {M, _, _} = Call <- Calls, lists:member(M, Now)],
            link_builtins(ordsets:union(Calls, lists:usort(More)), ordsets:union(Linked, Done), Options)
    end.

%% Restrict only compiler-owned exports. OTP keeps transitively called
%% private functions and removes the remaining unused definitions.
compile_builtin(Module, Called, Options) ->
    Base = atom_to_list(Module),
    {ok, Forms} = epp:parse_file(Base ++ ".erl", [], []),
    Exports = lists:append([Fs || {attribute, _, export, Fs} <- Forms]),
    Callbacks = callbacks(Module, Called),
    Keep = lists:usort(Called ++ Callbacks),
    [] = Keep -- Exports,
    Trim = fun
        ({attribute, Line, export, Fs}) ->
            {true, {attribute, Line, export, [FA || FA <- Fs, lists:member(FA, Keep)]}};
        ({attribute, _, behaviour, gen_server}) when Callbacks =:= [] -> false;
        (_) -> true
    end,
    {ok, Module, Beam} = compile:forms(lists:filtermap(Trim, Forms), [deterministic, report_errors | Options]),
    ok = file:write_file(Base ++ ".beam", Beam),
    imports(Beam).

%% gen_server dispatch and the benchmark observer do not appear in imports.
callbacks(aiv_rt, Called) ->
    case lists:any(fun({F, _}) ->
        lists:member(F, [stage_once, commit_once, confirm_once, confirm_mismatch])
    end, Called) of
        true -> [{observe_once, 1}, {init, 1}, {handle_call, 3}, {handle_cast, 2}];
        false -> []
    end;
callbacks(_, _) -> [].
