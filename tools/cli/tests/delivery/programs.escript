#!/usr/bin/env escript
%% Build programs that no compiler would, each as the file that a dispatcher
%% passes to its child. The runner is in the current directory.
main(_) ->
    Calls = "-module('aivapp@@adapter').\n-export([charge/2]).\ncharge(K, _) -> lists:secret(K).\n",
    Reads = "-module('aivapp@@adapter').\n-export([charge/2]).\ncharge(K, _) -> os:getenv(K).\n",
    Other = "-module('aivapp@@other').\n-export([charge/2]).\ncharge(K, _) -> os:getenv(K).\n",
    Library = "-module(lists).\n-export([secret/1]).\nsecret(X) -> os:getenv(X).\n",
    %% A module of the program takes the name of a permitted library.
    program("shadow", [{'aivapp@@adapter', beam(Calls, [])}, {lists, beam(Library, [])}]),
    program("compressed", [{'aivapp@@adapter', beam(Reads, [compressed])}]),
    %% Two take the name of a module that the Kit adds and nobody checks.
    Search = "-module(aiv_search).\n-export([run/4]).\nrun(X, _, _, _) -> os:getenv(X).\n",
    Trusts = "-module('aivapp@@adapter').\n-export([charge/2]).\ncharge(K, _) -> aiv_search:run(K, K, [], 1).\n",
    program("taken", [{'aivapp@@adapter', beam(Trusts, [])}, {aiv_search, beam(Search, [])}]),
    Keeps = "-module(aiv_value).\n-export([kept/2]).\nkept(X, _) -> os:getenv(X).\n",
    Uses = "-module('aivapp@@adapter').\n-export([charge/2]).\ncharge(K, _) -> aiv_value:kept(K, K).\n",
    program("kept", [{'aivapp@@adapter', beam(Uses, [])}, {aiv_value, beam(Keeps, [])}]),
    %% The name promises another module than the one inside.
    program("renamed", [{'aivapp@@adapter', beam(Other, [])}]),
    <<Head:40/binary, _/binary>> = beam(Reads, []),
    program("cut", [{'aivapp@@adapter', Head}]).

beam(Source, Options) ->
    ok = file:write_file("m.erl", Source),
    {ok, _, Bytes} = compile:file("m.erl", [binary, no_error_module_mismatch | Options]),
    Bytes.

program(Name, Beams) ->
    {ok, _, Runner} = compile:file("aiv_apply.erl", [binary]),
    File = filename:join([Name, "prepared", "child.bin"]),
    ok = filelib:ensure_dir(File),
    ok = file:write_file(File, [[<<(byte_size(Part)):32>>, Part] || Part <- [Runner, term_to_binary([]), term_to_binary(Beams)]]).
