#!/bin/sh
set -eu
. tools/test-groups.sh
ok() { echo done; }
bad() { echo failed; return 7; }
check_failure() {
    status=0
    output=$(test_pair "$1" "$2") || status=$?
    test "$status" -eq 7
    test "$output" = "$(printf '%s\n%s' "$3" "$4")"
}
for AIV_TEST_JOBS in 1 4; do
    output=$(test_pair ok ok)
    test "$output" = "$(printf 'done\ndone')"
    check_failure bad ok failed done
    check_failure ok bad done failed
    check_failure bad bad failed failed
done
if (AIV_TEST_JOBS=0 test_pair ok ok) 2>/dev/null; then exit 1; fi
require_passes 'test checks ... ok' checks
for report in '' 'test checks ... ignored' 'test other_checks ... ok' 'test checks ... FAILED'; do
    if require_passes "$report" checks 2>/dev/null; then exit 1; fi
done
