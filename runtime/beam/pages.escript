#!/usr/bin/env escript
%%! -noinput +fnu
-mode(compile).

%% Write a file for each page of a checked program that needs no server. The Kit gives the
%% plan, and this gives back what it refuses: a page that does not exist, a value that names
%% no file, and a link that leads nowhere.
main([Out]) ->
    {ok, Plan} = file:consult("pages.plan"),
    Get = fun(Key) -> proplists:get_value(Key, Plan) end,
    code:add_patha("."),
    %% The packager left only what the program itself calls in these.
    [begin {ok, Module, Beam} = compile:file(atom_to_list(Module) ++ ".erl", [binary, report_errors]),
           {module, Module} = code:load_binary(Module, "", Beam) end || Module <- [aiv_json, 'aiv@html', 'aiv@pages']],
    {Module, Name} = Get(view),
    Files = case Get(files) of none -> []; {Own, Value} -> Own:Value() end,
    Alone = Get(alone),
    Known = Alone ++ [tag(Page) || Page <- Files],
    Written = Get(written),
    %% A page with fields and no value in `files` has no file, so a link to it needs a server.
    Server = [Tag || Tag <- Get(all), not (lists:member(Tag, Written) andalso lists:member(Tag, Known))],
    [refuse({server, Tag}) || Page <- Files, Tag <- [tag(Page)], not lists:member(Tag, Written)],
    Pages = lists:usort([{address(Page), Page} || Page <- Alone ++ Files]),
    Addresses = #{Address => true || {Address, _} <- Pages},
    Names = #{Address => true || Address <- Get(names)},
    Leads = fun(Link) ->
        [Path | _] = binary:split(Link, <<"#">>),
        [File | _] = binary:split(Path, <<"?">>),
        is_map_key(Path, Addresses) orelse is_map_key(File, Names) orelse
            case 'aiv@pages':read(Path) of
                {ok, Page} -> lists:member(tag(Page), Server) orelse is_map_key(address(Page), Addresses);
                _ -> false
            end
    end,
    Write = fun({Address, Page}) ->
        Html = case Module:Name(Page) of
            {ok, Document} -> Document;
            {error, _} -> refuse({absent, Address});
            Document -> Document
        end,
        Text = 'aiv@html':render(Html),
        case lists:filter(fun(Link) -> not Leads(Link) end, links(Text)) of
            [] -> ok;
            [Link | _] -> refuse({link, Address, Link})
        end,
        Target = filename:join(Out, file(Address)),
        case filelib:ensure_dir(Target) =:= ok andalso file:write_file(Target, Text, [exclusive, raw]) of
            ok -> ok;
            {error, eexist} -> refuse({twice, Address});
            _ -> refuse({name, Address})
        end
    end,
    lists:foreach(Write, Pages),
    ok = file:write_file("pages.done", integer_to_binary(length(Pages))).

tag(Page) when is_atom(Page) -> Page;
tag(Page) -> element(1, Page).

address(Page) -> {url, Address} = 'aiv@pages':address(Page), Address.

%% The text of a page has " as &quot;, so this stands nowhere else.
links(Text) ->
    case re:run(Text, <<" (?:href|src)=\"(/[^\"]*)\"">>, [global, {capture, [1], binary}]) of
        {match, All} -> [binary:replace(Link, <<"&amp;">>, <<"&">>, [global]) || [Link] <- lists:usort(All)];
        nomatch -> []
    end.

%% A host of files looks for the decoded path, so that is the name.
file(<<"/">>) -> <<"index.html">>;
file(<<$/, Address/binary>> = Whole) ->
    %% The last slash ends the address. Any other one can come from a value.
    Parts = binary:split(uri_string:percent_decode(binary:part(Address, 0, byte_size(Address) - 1)), <<"/">>, [global]),
    Good = fun(Part) -> byte_size(Part) > 0 andalso byte_size(Part) =< 255 andalso Part =/= <<".">> andalso Part =/= <<"..">>
        andalso binary:match(Part, [<<0>>, <<"\\">>]) =:= nomatch end,
    case lists:all(Good, Parts) of
        true -> filename:join(Parts ++ [<<"index.html">>]);
        false -> refuse({name, Whole})
    end.

refuse(Why) ->
    ok = file:write_file("pages.refused", refusal(Why)),
    halt(1).

refusal({Why, Tag}) when is_atom(Tag) -> [atom_to_list(Why), $\n, atom_to_list(Tag)];
refusal({Why, Address}) -> [atom_to_list(Why), $\n, Address];
refusal({Why, Address, Link}) -> [atom_to_list(Why), $\n, Address, $\n, Link].
