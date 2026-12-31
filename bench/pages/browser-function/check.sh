#!/bin/sh
set -eu
d=bench/pages/browser-function
bin/aivk check "$d"
bin/javascript/aivk build "$d" --target javascript
wc -c "$d"/build/js/*.mjs
# Give the same equations a console entry for the four expected results.
result=$({ cat "$d/cases.aivl"; sed '/^main = Nil$/d' "$d/src/main.aivl"; } | bin/aivk single)
echo "$result"
test "$result" = 'Four cases passed on OTP'
for project in bench/pages/ebb/site examples/hello; do
    if reply=$(bin/javascript/aivk prepare "$project" --target javascript --plan 2>&1); then
        echo "Unexpected JavaScript plan for $project" >&2
        exit 1
    fi
    echo "$reply" | jq -e '.code == "J001"' > /dev/null
    echo "$project refused with J001"
done

cd "$d/build"
slip_browser() { playwright-cli --session "slip-$$" "$@"; }
slip_browser open "$@" about:blank
trap 'slip_browser close' EXIT
result=$(slip_browser --raw run-code --filename=../browser-check.js)
echo "$result"
test "$result" = '"All four rows agree with the slip. No further requests."'
