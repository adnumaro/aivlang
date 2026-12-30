#!/usr/bin/env escript
%%! -noinput +fnu
-mode(compile).

%% Write a file for each page of a checked program that needs no server. The Kit gives the
%% plan, and this gives back what it refuses: a page that does not exist, a value that names
%% no file, and a link that leads nowhere. It also gives back the images of other sites, each
%% with its page, and the Kit looks for those sites in the contract.
main([Out]) ->
    {ok, Plan} = file:consult("pages.plan"),
    Get = fun(Key) -> proplists:get_value(Key, Plan) end,
    code:add_patha("."),
    %% The packager left only what the program itself calls in these.
    [begin {ok, Module, Beam} = compile:file(atom_to_list(Module) ++ ".erl", [binary, report_errors]),
           {module, Module} = code:load_binary(Module, "", Beam) end || Module <- [aiv_json, 'aiv@html', 'aiv@pages']],
    {Module, Name} = Get(view),
    Files = case Get(write) of none -> []; {Own, Value} -> Own:Value() end,
    %% One page has one address, so the same one twice is one file. Two things of the data had
    %% the same name then, and one of them would be on no page.
    Places = maps:groups_from_list(fun({_, Page}) -> Page end, fun({Place, _}) -> Place end,
                                   [One || {_, Page} = One <- lists:enumerate(Files), is_tuple(Page)]),
    [refuse({repeated, address(Page), iolist_to_binary(io_lib:format("~b ~b", [First, Second]))})
        || {Page, [First, Second | _]} <- lists:sort(maps:to_list(Places))],
    Alone = Get(alone),
    Known = Alone ++ [tag(Page) || Page <- Files],
    Written = Get(written),
    %% A page with fields and no value in `write` has no file, so a link to it needs a server.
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
    %% A link of the source to a page that its view does not know. Only a view without effects
    %% can say so here.
    [case Module:Name(Page) of
        {error, _} -> refuse({nowhere, address(Page), integer_to_binary(Place)});
        _ -> ok
    end || Get(tries), {Page, Place} <- lists:ukeysort(1, Get(links)), lists:member(tag(Page), Get(pure))],
    Dress = Get(dress),
    Write = fun({Address, Page}) ->
        Text = case {Page, Get(tries)} of
            {'404', _} -> {Self, Lost} = Get(missing), 'aiv@html':render(Self:Lost());
            {_, false} -> 'aiv@pages':document(Page, Module:Name(Page));
            {_, true} ->
                case Module:Name(Page) of
                    {ok, Html} -> 'aiv@pages':document(Page, Html);
                    {error, _} -> refuse({absent, Address})
                end
        end,
        case lists:filter(fun(Link) -> not Leads(Link) end, links(Text)) of
            [] -> ok;
            [Link | _] -> refuse({link, Address, Link})
        end,
        case Dress =/= none andalso needs_dress(Text) andalso not loads_dress(Text, Dress) of
            true -> refuse({dress, Address});
            false -> ok
        end,
        Target = filename:join(Out, file(Address)),
        case filelib:ensure_dir(Target) =:= ok andalso file:write_file(Target, Text, [exclusive, raw]) of
            ok -> [[Address, $\n, Image, $\n] || Image <- images(Text)];
            {error, eexist} -> refuse({twice, Address});
            _ -> refuse({name, Address})
        end
    end,
    Images = lists:map(Write, Pages),
    %% The hosts of files give this one for every address without a file.
    Lost = [Write({<<"/404.html">>, '404'}) || Get(missing) =/= none],
    ok = file:write_file("pages.images", [Images, Lost]),
    ok = file:write_file("pages.done", integer_to_binary(length(Pages))).

tag(Page) when is_atom(Page) -> Page;
tag(Page) -> element(1, Page).

address(Page) -> {url, Address} = 'aiv@pages':address(Page), Address.

%% The text of a page has " as &quot;, so these stand nowhere else.
links(Text) -> named(Text, <<" (?:href|src)=\"(/[^\"]*)\"">>).
%% html.look owns the aiv-look- class prefix. Check each written page,
%% including the missing page, before replacing the previous output.
needs_dress(Text) ->
    re:run(Text, <<" class=\"(?:[^\"]* )?aiv-look-">>, [{capture, none}]) =:= match.

loads_dress(Text, Dress) ->
    Sheets = named(Text, <<"<link rel=\"stylesheet\" href=\"(/[^\"?#]*)">>),
    lists:any(fun(Path) -> lists:member(Path, Dress) end, Sheets).

images(Text) -> named(Text, <<"<(?:img src|link rel=\"icon\" href)=\"([a-zA-Z]+://[^\"]*)\"">>).

named(Text, Pattern) ->
    case re:run(Text, Pattern, [global, {capture, [1], binary}]) of
        {match, All} -> [binary:replace(Link, <<"&amp;">>, <<"&">>, [global]) || [Link] <- lists:usort(All)];
        nomatch -> []
    end.

%% A host of files looks for the decoded path, so that is the name.
file(<<"/">>) -> <<"index.html">>;
file(<<"/404.html">>) -> <<"404.html">>;
file(<<$/, Address/binary>> = Whole) ->
    %% The last slash ends the address. A value has its own ones as %2F, and a host of files
    %% would look for that page in other folders than the links say.
    Parts = [uri_string:percent_decode(Part) || Part <- binary:split(binary:part(Address, 0, byte_size(Address) - 1), <<"/">>, [global])],
    lists:any(fun(Part) -> binary:match(Part, <<"/">>) =/= nomatch end, Parts) andalso refuse({slash, Whole}),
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
