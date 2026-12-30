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
    printf '%s SHA-256 %s\n' "$1" "$expected"
}
verify "First delivery" "$source/reference/Programme.html"
verify "Waiting list" "$out/design/Programme.html"
sed 's/places: TwoLeft,/places: Waiting,/' "$source/site/src/main.aivl" > "$out/site/src/main.aivl"
sed 's/Two places left/Waiting list/' "$source/site/src/cases.aivl" > "$out/site/src/cases.aivl"
bin/aivk check --browser "$source/site"
bin/aivk check --browser "$out/site"
status=0
report() {
    bin/aivk compare --json --project "$1" "$2/Programme.html" "$4" "$5" > "$out/$3.json" || status=$?
    jq -e --arg design "$3" '{design: $design, ok, artboards, different, not_pressed,
        findings: (.findings | group_by(.code) | map({code: .[0].code, count: length}))}' "$out/$3.json"
}
compare() {
    report "$1" "$2" "$3" Programme@390=/ Programme@1440=/
    # Start a separate walk after a named press on both sides at each width.
    filter='Only show available places'
    report "$1" "$2" "$3-filter" \
        "Programme@390 > $filter=/ > $filter" "Programme@1440 > $filter=/ > $filter"
    jq -e --arg label "$filter" '
        [.artboards[].artboard] == ["Programme@390 > " + $label, "Programme@1440 > " + $label]
        and all(.artboards[]; .not_compared == null and .states > 0)
    ' "$out/$3-filter.json" >/dev/null || {
        echo "Missing an explicit filter visit for $3" >&2
        status=1
    }
}
compare "$source/site" "$source/reference" original
compare "$out/site" "$out/design" changed
exit "$status"
