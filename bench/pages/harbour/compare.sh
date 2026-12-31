#!/bin/sh
# Run from the repository root after just build.
set -eu
root=${1:-.}
kit=$root/bin/aivk
source=$root/examples/pages
out=$(mktemp -d)
printf 'Harbour reports in %s\n' "$out"
mkdir "$out/site"
cp -R "$source/aiv.toml" "$source/contracts" "$source/src" "$source/static" "$out/site/"
"$kit" check --browser "$out/site"

compare() {
    "$kit" compare --json --project "$out/site" bench/pages/harbour/Search.html \
        'Search@390=/search/' 'Search@390 > Titles only=/search/ > Titles only' > "$out/$1.json"
}
compare search
jq -e '.ok and [.artboards[].artboard] == ["Search@390", "Search@390 > Titles only"]
    and all(.artboards[]; .not_compared == null and .states > 0 and .same == .states)' "$out/search.json"

# Keep the native check mark, but remove the rule that hides the summaries.
sed '/#titles:checked/d' "$source/static/site.css" > "$out/site/static/site.css"
if compare inert; then
    echo 'The comparison missed both visible summaries after selecting Titles only.' >&2
    exit 1
fi
jq -e '(.ok == false) and (.different | length > 0)
    and any(.artboards[]; .artboard == "Search@390 > Titles only" and .same < .states)
    and all(.different[]; .state == "Search@390 > Titles only" and .pixels > 0)
    and any(.findings[]; .code == "Y021")' "$out/inert.json"
