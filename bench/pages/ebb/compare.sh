#!/bin/sh
# Run from the repository root after just build.
set -eu
source=bench/pages/ebb
out=$(mktemp -d)
printf 'Comparison files in %s\n' "$out"
mkdir "$out/site" "$out/design"
cp -R "$source/site/aiv.toml" "$source/site/contracts" "$source/site/static" "$source/site/src" "$out/site/"
cp "$source/reference/Programme.html" "$out/design/"
patch -s -d "$out/design" -p1 < "$source/reference/waiting-list.patch"
verify() {
    expected=$(awk -F '`' -v label="$1" 'index($0, "| " label " |") == 1 {print $2}' "$source/reference/README.md")
    test "$(shasum -a 256 "$2" | cut -d ' ' -f1)" = "$expected" || {
        echo "Unexpected design digest for $1" >&2
        exit 1
    }
}
verify "First delivery" "$source/reference/Programme.html"
verify "Waiting list" "$out/design/Programme.html"
sed 's/places: TwoLeft,/places: Waiting,/' "$source/site/src/main.aivl" > "$out/site/src/main.aivl"
sed 's/Two places left/Waiting list/' "$source/site/src/cases.aivl" > "$out/site/src/cases.aivl"
bin/aivk check "$source/site"
bin/aivk check "$out/site"
status=0
compare() {
    bin/aivk compare --json --project "$1" "$2/Programme.html" Programme@390=/ Programme@1440=/ > "$out/$3.json" || status=$?
    jq -e '{ok, artboards, findings: (.findings | group_by(.code) | map({code: .[0].code, count: length}))}' "$out/$3.json"
}
compare "$source/site" "$source/reference" original
compare "$out/site" "$out/design" changed
exit "$status"
