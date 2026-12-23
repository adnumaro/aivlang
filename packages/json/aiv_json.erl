%% Compiler-owned value operations. No keys are interned as atoms.
-module(aiv_json).
-export([get/2, integer/2, value/1, has/2, at/2, items/1, keys/1, size/1, kind/1, text/2, int/2,
         decimal/2, bool/2, matches/2, split/2, trim/1, nonblank/1, utf16/1,
         str/1, num/1, flag/1, array/1, obj/1, null/0]).

integer(N, _) when is_integer(N) -> N;
integer(_, F) -> F.
value(V) -> V.

get(#{ } = Map, Key) -> maps:get(Key, Map, null);
get(_, _) -> null.

has(Map, Key) when is_map(Map) -> maps:is_key(Key, Map);
has(_, _) -> false.

at([X | _], 0) -> X;
at([_ | Rest], N) when N > 0 -> at(Rest, N-1);
at(_, _) -> null.
items(L) when is_list(L) -> L;
items(_) -> [].
keys(M) when is_map(M) -> lists:sort(maps:keys(M));
keys(_) -> [].

size(B) when is_binary(B) -> length(unicode:characters_to_list(B));
size(L) when is_list(L) -> length(L);
size(M) when is_map(M) -> map_size(M);
size(_) -> 0.

kind(B) when is_binary(B) -> <<"string">>;
kind(N) when is_number(N) -> <<"number">>;
kind(B) when is_boolean(B) -> <<"boolean">>;
kind(L) when is_list(L) -> <<"array">>;
kind(M) when is_map(M) -> <<"object">>;
kind(null) -> <<"null">>.

text(B, _) when is_binary(B) -> B;
text(_, F) -> F.
int(N, _) when is_integer(N) -> N;
int(B, F) when is_binary(B), byte_size(B) =< 128 ->
    try binary_to_integer(B) catch error:badarg -> F end;
int(_, F) -> F.
decimal(N, F) when is_number(N) ->
    try float(N) catch error:badarg -> F end;
decimal(_, F) -> F.
bool(B, _) when is_boolean(B) -> B;
bool(_, F) -> F.
%% One search holds at most 16 MB and uses a limited number of reductions. A level
%% of the engine takes 144 bytes and 16 for each group, and three times that while
%% its block doubles. Past a limit the answer is false.
matches(Text, Regex) when byte_size(Regex) =< 1024 ->
    maybe
        {ok, Pattern} ?= re:compile(Regex, [unicode]),
        Budget = budget(Regex, byte_size(Text)),
        true ?= Budget > 0,
        Levels = 16777216 div (3 * (144 + 16 * groups(Regex))),
        search(Text, Pattern, [{capture, none}, {match_limit_recursion, Levels}], Budget)
    else _ -> false end;
matches(_, _) -> false.
%% The reductions for one search. OTP charges a long scan of one class as a single
%% time slice, so a text over 200 KB gets fewer. One pass over 1 MiB takes 131,078.
%% OTP does not count all the work of a back reference, \X, a script run and
%% [^b]{100} without case. A step of them can read the whole text, which has to be
%% short. And the engine can end the process and print the text at a heap limit
%% that the pattern sets, or in a recursion. Such a pattern gets none.
budget(Regex, Size) ->
    Has = fun(Form) -> re:run(Regex, Form, [unicode, {capture, none}]) =:= match end,
    Special = Has("\\(\\*|\\(\\?[^:=!>|<]|\\\\[1-9gkX]"),
    Ends = Special andalso
        (Has("^(\\(\\*[A-Z0-9_=]+\\))*\\(\\*LIMIT_HEAP=") orelse
         Has("^(?s:[^\\\\]|\\\\.)*?(\\(\\?([-+]?[0-9]+|R)[()]|\\(\\?(&|P>)|\\\\g[<'])")),
    Uncounted = Special andalso
        (Has("\\\\[1-9gkX]|\\(\\?P=|\\(\\*(a?sr|(atomic_)?script_run):") orelse
         Has("\\(\\?[a-zA-Z^-]*i") andalso Has("\\[\\^(\\\\[^\\]]*|[^\\\\])\\]\\s*\\{\\s*[0-9]{3}")),
    if
        Ends -> 0;
        not Uncounted -> min(1000000, 200000000000 div max(Size, 1));
        Size =< 2048 -> min(10000, 10000000 div max(Size, 1));
        true -> 0
    end.
%% The search reports its own reductions, so the load of the machine decides
%% nothing. A second process looks at it, ends it past the budget and ends with
%% the caller. The caller has no link and gets one message.
search(Text, Pattern, Limits, Budget) ->
    Caller = self(),
    Search = fun() ->
        Fits = try re:run(Text, Pattern, Limits) =:= match catch error:_ -> false end,
        {_, Used} = process_info(self(), reductions),
        exit({Fits, Used})
    end,
    {_, Watch} = spawn_monitor(fun() ->
        process_flag(trap_exit, true),
        monitor(process, Caller),
        exit(watch(Search, spawn_link(Search), Budget, 0))
    end),
    receive {'DOWN', Watch, _, _, Fits} -> Fits =:= true end.
%% A look adds up to 20 reductions to the search. So the watch allows 100 for each,
%% and a search that fits thanks to them runs again and nobody looks.
watch(Search, Pid, Budget, Looks) ->
    Allowed = Budget + 100 * Looks,
    receive
        {'EXIT', Pid, {true, Used}} when Used > Budget, Used =< Allowed ->
            Again = spawn_link(Search),
            receive {'EXIT', Again, {true, Exact}} -> Exact =< Budget; _ -> false end;
        {'EXIT', Pid, {true, Used}} -> Used =< Budget;
        _ -> false
    after 5 + 5 * Looks ->
        case process_info(Pid, reductions) of
            {_, Used} when Used > Allowed -> false;
            _ -> watch(Search, Pid, Budget, Looks + 1)
        end
    end.
%% The groups of a pattern that compiles. {0} skips it. \E and the line break end
%% a \Q or a comment that it leaves open. The last group always matches, so the
%% list holds the whole match, every group and that one. An item such as (*UTF)
%% has to come first and does not compile in there. Then each "(" counts.
groups(Regex) ->
    maybe
        {ok, Skipped} ?= re:compile(["(?:", Regex, "\\E\n){0}()"], [unicode]),
        {match, All} ?= re:run(<<>>, Skipped, [{capture, all, index}]),
        length(All) - 2
    else _ -> length(binary:matches(Regex, <<"(">>)) end.
split(B, <<>>) -> [B];
split(B, Sep) -> binary:split(B, Sep, [global]).
trim(B) -> string:trim(B).

%% Freeze the 25 White_Space scalars for document-v1 independently of
%% string:trim/1. Stop at the first other scalar without copying the text.
nonblank(<<>>) -> false;
nonblank(<<C/utf8, Rest/binary>>)
    when C >= 9, C =< 13;
         C =:= 32; C =:= 16#85; C =:= 16#A0; C =:= 16#1680;
         C >= 16#2000, C =< 16#200A;
         C =:= 16#2028; C =:= 16#2029; C =:= 16#202F;
         C =:= 16#205F; C =:= 16#3000 -> nonblank(Rest);
nonblank(<<_/utf8, _/binary>>) -> true.

utf16(B) -> byte_size(unicode:characters_to_binary(B, utf8, utf16)) div 2.
str(B) -> B.
num(N) -> N.
flag(B) -> B.
array(L) -> L.
obj(Pairs) -> maps:from_list(Pairs).
null() -> null.
