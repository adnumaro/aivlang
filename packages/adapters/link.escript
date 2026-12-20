#!/usr/bin/env escript
%%! -noinput -no_dot_erlang
%% Only the trusted Kit installer supplies packages. The local index detects
%% corruption, not an attacker with write access to the entire installation.
-mode(compile).
-include_lib("kernel/include/file.hrl").

main([Root | [_ | _] = Packages]) ->
    code:del_path("."),
    try
        absolute = filename:pathtype(Root),
        _ = lists:foldl(fun directory/2, "/", filename:split(Root)),
        true = length(Packages) =:= length(lists:usort(Packages)),
        {Flags, Modules} = lists:unzip([package(Root, P) || P <- Packages]),
        {ok, #file_info{type = regular}} = file:read_link_info("aiv_bridge.erl"),
        {ok, aiv_bridge, Bridge} = compile:noenv_file("aiv_bridge.erl",
            [binary, deterministic, warnings_as_errors | Flags]),
        Files = [{"aiv_bridge.beam", Bridge} | lists:append(Modules)],
        lists:foreach(fun stage/1, Files)
    catch
        throw:Reason -> fail(Reason);
        _:_ -> fail("invalid or missing Kit package, index or adapter")
    end;
main(_) -> fail("expected an absolute Kit root and approved packages").

fail(Reason) ->
    io:format(standard_error, "External link failed: ~s~n", [Reason]),
    halt(1).

%% No module names or paths are obtained from the application or the index.
package(Root, "decimal") ->
    {{d, 'AIV_DECIMAL'}, load(Root, "decimal",
        <<"d965b1477e3265351fa10f545c318b057254873bee9b86b26e9ed5c474483c75\n">>,
        [{'Elixir.Decimal', [{new,1}, {add,2}, {to_string,2}]},
         {'Elixir.Decimal.Context', [{get,0}, {set,1}]},
         {'Elixir.Process', [{get,2}, {put,2}]}], ["LICENSE.txt", "ELIXIR-LICENSE", "NOTICE"])};
package(Root, "gleam_stdlib") ->
    {{d, 'AIV_GLEAM_STDLIB'}, load(Root, "gleam_stdlib",
        <<"7c69c71d8c493ae11a5184828a77110eb05a7786ebf8b25b36a72f879c3ee107\n">>,
        [{gleam@string, [{reverse,1}, {uppercase,1}]}, {gleam_stdlib, [{identity,1}]}],
        ["LICENCE"])};
package(_, _) -> throw("unknown package").

load(Root, Name, Checksum, Modules, Licenses) ->
    Dir = directory(Name, Root),
    Ebin = directory("ebin", Dir),
    Checksum = read(Dir, "source.sha256", 65),
    Index = read(Dir, "SHA256SUMS", 4096),
    Inputs = [{M, Fs, File, read(Ebin, File, 1048576)}
        || {M, Fs} <- Modules, File <- [atom_to_list(M) ++ ".beam"]],
    Notices = [{File, read(Dir, File, 65536)} || File <- Licenses],
    Sources = Notices ++ [{"ebin/" ++ File, Bytes} || {_, _, File, Bytes} <- Inputs],
    Lines = [<<(binary:encode_hex(crypto:hash(sha256, Bytes), lowercase))/binary,
               "  ", (list_to_binary(File))/binary>> || {File, Bytes} <- Sources],
    case lists:sort(binary:split(Index, <<"\n">>, [global])) =:= lists:sort([<<>> | Lines]) of
        true -> [verify(Input) || Input <- Inputs] ++
                [{"AIV-LICENSE-" ++ Name ++ "-" ++ File, Bytes} || {File, Bytes} <- Notices];
        false -> throw("Kit package checksum mismatch")
    end.

%% Check every directory down to ebin. Never add the package to the code
%% path or run its build tools, modules or application callbacks at link time.
directory("..", _) -> throw("unsafe Kit path");
directory(Part, Parent) ->
    Path = filename:join(Parent, Part),
    {ok, #file_info{type = directory}} = file:read_link_info(Path),
    Path.

read(Dir, File, Max) ->
    Path = filename:join(Dir, File),
    {ok, #file_info{type = regular, size = Size}} = file:read_link_info(Path),
    true = Size =< Max,
    {ok, Data} = file:read_file(Path),
    Size = byte_size(Data),
    Data.

verify({Module, Required, File, Bytes}) ->
    {ok, {Module, [{exports, Exports}]}} = beam_lib:chunks(Bytes, [exports]),
    [] = Required -- Exports,
    {ok, {Module, Code}} = beam_lib:strip(Bytes),
    {File, Code}.

stage({"AIV-LICENSE-" ++ _ = File, Data}) -> write_new(File, Data);
stage({File, Code}) ->
    Module = list_to_existing_atom(filename:rootname(File)),
    case code:which(Module) of
        non_existing -> write_new(File, Code);
        _ -> throw("module name already reserved by OTP")
    end.

write_new(File, Data) ->
    case file:write_file(File, Data, [exclusive]) of
        ok -> ok;
        _ -> throw("output path already used or unwritable")
    end.
