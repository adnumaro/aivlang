#!/usr/bin/env escript
%%! -noinput
%% Ask the packager's check about one function at a time. Print each answer
%% that differs from the expected one. The checker is in the current directory.
main(_) ->
    {ok, _, Checker} = compile:file("aiv_apply.erl", [binary]),
    {module, aiv_apply} = code:load_binary(aiv_apply, "", Checker),
    Refused = [
        %% The client's own entrances, by name, as a value and by message.
        {"t(X) -> aiv_outbound:deliver(X, X, X).", "calls aiv_outbound:deliver/3"},
        {"t(_) -> aiv_outbound:start().", "calls aiv_outbound:start/0"},
        {"t(_) -> [#{here => fun aiv_outbound:deliver/3}].", "calls aiv_outbound:deliver/3"},
        {"t(X) -> aiv_outbound ! X.", "sends a message"},
        {"t(X) -> gen_server:call(aiv_outbound, X).", "calls gen_server:call/2"},
        {"t(X) -> X:deliver(1, 2, 3).", "calls a function that it computes"},
        %% Its process, its code and its start.
        {"t(X) -> sys:get_state(X).", "calls sys:get_state/1"},
        {"t(X) -> code:load_binary(aiv_outbound, X, X).", "calls code:load_binary/3"},
        {"t(X) -> aiv_entry:main(X).", "calls aiv_entry:main/1"},
        {"-on_load(l/0).\nl() -> ok.\nt(X) -> X.", "runs code while it loads"},
        %% The machine around it.
        {"t(X) -> os:cmd(X).", "calls os:cmd/1"},
        {"t(X) -> os:getenv(X).", "calls os:getenv/1"},
        {"t(X) -> file:read_file(X).", "calls file:read_file/1"},
        {"t(X) -> io:put_chars(X).", "calls io:put_chars/1"},
        {"t(X) -> spawn(X).", "calls erlang:spawn/1"},
        %% The Kit's runtime and packages, past what they offer to a program.
        {"t(X) -> aiv_rt:observe_once(X).", "calls aiv_rt:observe_once/1"},
        {"t(X) -> aiv_rt:handle_call(X, X, X).", "calls aiv_rt:handle_call/3"},
        {"t(X) -> 'Elixir.Decimal':new(X).", "calls Elixir.Decimal:new/1"},
        {"t(X) -> aiv_search:watch(X, X, X, X).", "calls aiv_search:watch/4"},
        %% The terms that the host keeps, and the module that keeps those of a program.
        {"t(X) -> persistent_term:get(X).", "calls persistent_term:get/1"},
        {"t(X) -> persistent_term:get(X, X).", "calls persistent_term:get/2"},
        {"t(X) -> persistent_term:put(X, X).", "calls persistent_term:put/2"},
        {"t(_) -> [fun persistent_term:get/0].", "calls persistent_term:get/0"},
        {"t(X) -> aiv_value:module_info(X).", "calls aiv_value:module_info/1"}
    ],
    Accepted = [
        "t(X) -> aiv_outbound:'shop@find'(X).",
        "t(X) -> aiv_rt:println(X).",
        "t(X) -> aiv_rt:tap(X, X).",
        "t(_) -> aiv_rt:now().",
        "t(X) -> aiv_rt:commit_once(X, X, X, X).",
        "t(X) -> aiv_bridge:decimal_add(X, X).",
        "t(X) -> aiv_search:run(X, X, X, X).",
        "t(_) -> aiv_value:kept({aiv_value, 'aivapp@@m', t}, fun() -> [1] end).",
        "t(X) -> lists:map(fun aiv@flow:step/1, maps:keys(X))."
    ],
    [differs(Code, Why, answer(Code)) || {Code, Why} <- Refused],
    [differs(Code, "", answer(Code)) || Code <- Accepted],
    io:format("~b refused, ~b accepted~n", [length(Refused), length(Accepted)]).

answer(Code) ->
    Beams = #{'aivapp@@m' => beam("aivapp@@m", Code), 'aiv@flow' => beam("aiv@flow", "t(X) -> X.\nstep(X) -> X.")},
    string:trim(aiv_apply:shared(Beams)).

differs(_, "", <<>>) -> ok;
differs(Code, Why, Answer) ->
    case iolist_to_binary(["aivapp@@m aivapp@@m ", Why]) of
        Answer -> ok;
        _ -> io:format("~s~n  expected ~s~n  got ~s~n", [Code, Why, Answer])
    end.

beam(Name, Code) ->
    ok = file:write_file("m.erl", ["-module('", Name, "').\n-compile([export_all, nowarn_export_all]).\n", Code, "\n"]),
    {ok, _, Beam} = compile:file("m.erl", [binary, no_error_module_mismatch]),
    Beam.
