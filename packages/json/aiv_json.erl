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
%% One search holds at most 16 MB. A level of the engine takes 144 bytes and 16
%% for each group, and three times that while its block doubles.
matches(Text, Regex) when byte_size(Regex) =< 1024 ->
    try case re:compile(Regex, [unicode]) of
        {ok, Pattern} ->
            Levels = 16777216 div (3 * (144 + 16 * groups(Regex))),
            re:run(Text, Pattern, [{capture, none}, {match_limit, 100000},
                                   {match_limit_recursion, Levels}]) =:= match;
        {error, _} -> false
    end catch error:badarg -> false end;
matches(_, _) -> false.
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
