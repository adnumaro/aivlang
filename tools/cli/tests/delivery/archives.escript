#!/usr/bin/env escript
%% Build program archives that no compiler would, in the current directory,
%% and the request of one operation.
main(_) ->
    ok = file:write_file("request", term_to_binary({'aivapp@@adapter', charge, [<<"HOME">>, x]})),
    Calls = "-module('aivapp@@adapter').\n-export([charge/2]).\ncharge(K, _) -> lists:secret(K).\n",
    Reads = "-module('aivapp@@adapter').\n-export([charge/2]).\ncharge(K, _) -> os:getenv(K).\n",
    Other = "-module('aivapp@@other').\n-export([charge/2]).\ncharge(K, _) -> os:getenv(K).\n",
    Library = "-module(lists).\n-export([secret/1]).\nsecret(X) -> os:getenv(X).\n",
    %% A module of the program takes the name of a permitted library.
    archive("shadow", [{"aivapp@@adapter.beam", beam(Calls, [])}, {"lists.beam", beam(Library, [])}]),
    archive("compressed", [{"aivapp@@adapter.beam", beam(Reads, [compressed])}]),
    %% The file name promises another module than the one inside.
    archive("renamed", [{"aivapp@@adapter.beam", beam(Other, [])}]),
    <<Head:40/binary, _/binary>> = beam(Reads, []),
    archive("cut", [{"aivapp@@adapter.beam", Head}]).

beam(Source, Options) ->
    ok = file:write_file("m.erl", Source),
    {ok, _, Bytes} = compile:file("m.erl", [binary, no_error_module_mismatch | Options]),
    Bytes.

archive(Name, Files) ->
    ok = escript:create(Name ++ ".escript", [shebang, {archive, Files, []}]).
