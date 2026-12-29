#!/bin/sh
# Maintainer command only. Never run during a build or from an application.
set -eu
cd "$(dirname "$0")"
umask 077
work=$(mktemp -d "${TMPDIR:-/tmp}/aiv-web-standards.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 2' HUP INT TERM

unknown() {
    echo "Unverified: $1. Check the sources manually." >&2
    exit 2
}

fetch() {
    code=$(curl -q --proto '=https' --silent --show-error --fail \
        --connect-timeout 5 --max-time 20 --max-filesize 2097152 \
        --output "$work/$1" --write-out '%{http_code}' "$2") || unknown "$1 download failed"
    [ "$code" = 200 ] || unknown "$1 did not return HTTP 200"
}

fetch html https://html.spec.whatwg.org/multipage/
fetch css https://www.w3.org/TR/css/
bcd=https://raw.githubusercontent.com/mdn/browser-compat-data/main/css
fetch grid "$bcd/properties/grid-template-columns.json"
fetch container "$bcd/at-rules/container.json"
fetch sizing "$bcd/properties/container-type.json"

report=$(jq -ner --slurpfile saved snapshot.json \
    --rawfile html "$work/html" --rawfile css "$work/css" \
    --slurpfile grid "$work/grid" --slurpfile container "$work/container" \
    --slurpfile sizing "$work/sizing" -f review.jq 2>/dev/null) ||
    unknown "missing, ambiguous or malformed revision or support data"

if [ "$report" != unchanged ]; then
    printf '%s\n' "$report" "Review manually before editing snapshot.json."
    exit 1
fi
echo "No change in tracked revisions or support data. This is not a conformance check."
