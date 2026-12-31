#!/bin/sh
# From the repository root with a built server Kit and Chromium.
set -eu
d=bench/pages/state-delivery
mkdir -p "$d/build"
bin/aivk compare --json --project "$d" "$d/reference/Workshops.html" \
    Workshops@390=/local/ 'Workshops@390 > Titles only=/local/ > Titles only' \
    Workshops@1440=/local/ 'Workshops@1440 > Titles only=/local/ > Titles only' > "$d/build/comparison.json"
jq -e '.ok and .not_pressed == {} and (.artboards | length == 4 and
    all(.not_compared == null and .states > 0 and .states == .same))' "$d/build/comparison.json"
