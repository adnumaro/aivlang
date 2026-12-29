#!/bin/sh
# Exercise the complete command offline, including transport errors and exit codes.
set -eu

curl() {
    while [ "$1" != --output ]; do shift; done
    case "$2" in
        */html)
            hash=dfb63a41172a0a91253f9165cf6db69cd6a396ca
            case "$scenario" in
                network) return 7 ;;
                redirect) echo 302; return ;;
                missing) hash= ;;
                revision) hash=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa ;;
            esac
            echo "<a href=/commit-snapshots/$hash/ class=changes id=commit-snapshot-link>" > "$2" ;;
        */css)
            marker='This version: <dd><a class="u-url" href="https://www.w3.org/TR/2026/NOTE-css-2026-20260622/">'
            echo "$marker" > "$2"
            if [ "$scenario" = ambiguous ]; then echo "$marker" >> "$2"; fi ;;
        */grid|*/container|*/sizing)
            jq -n --arg name "${2##*/}" --arg scenario "$scenario" '
              def entry($c; $f; $s):
                {__compat: {status: {standard_track:true, experimental:false, deprecated:false},
                  support: {chrome:{version_added:$c}, firefox:{version_added:$f}, safari:{version_added:$s}}}};
              if $name == "grid" then
                .css.properties["grid-template-columns"] = {
                  repeat: (entry("57";"76";"10.1") | .__compat.support.firefox = [.__compat.support.firefox, {version_added:"52",version_removed:"76"}]),
                  minmax: entry("57";"52";"10.1")}
                | if $scenario == "baseline" then .css.properties["grid-template-columns"].repeat.__compat.support.chrome.partial_implementation = true end
              elif $name == "container" then
                .css["at-rules"].container = entry("105";"110";"16")
                | if $scenario == "modern" then .css["at-rules"].container.__compat.support.firefox.version_added = "111" end
              else
                .css.properties["container-type"]["inline-size"] = entry("105";"110";"16")
                | if $scenario == "malformed" then del(.css.properties["container-type"]["inline-size"].__compat.support.safari) end
              end' > "$2" ;;
        *) return 1 ;;
    esac
    echo 200
}

expect() {
    scenario=$1
    code=0
    output=$( . "$(dirname "$0")/check.sh" 2>&1 ) || code=$?
    if [ "$code" != "$2" ] || ! printf '%s\n' "$output" | grep -Fq "$3"; then
        echo "Failed: $scenario (exit $code)" >&2
        exit 1
    fi
}

expect same 0 'No change'
expect revision 1 'General revision changed (html)'
expect baseline 1 'Support data changed (baseline): grid-template-columns.repeat'
expect modern 1 'Support data changed (modern): @container'
for problem in network redirect missing ambiguous malformed; do
    expect "$problem" 2 'Unverified'
done
echo 'Web standards fixtures passed offline.'
