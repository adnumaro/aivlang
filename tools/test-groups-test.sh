#!/bin/sh
set -eu
. tools/test-groups.sh
ok() { echo done; }
bad() { return 7; }
for AIV_TEST_JOBS in 1 4; do
    test "$(test_pair ok ok)" = "$(printf 'done\ndone')"
    if test_pair bad ok >/dev/null || test_pair ok bad >/dev/null; then exit 1; fi
done
if (AIV_TEST_JOBS=0 test_pair ok ok) 2>/dev/null; then exit 1; fi
require_passes 'test checks ... ok' checks
for report in '' 'test checks ... ignored' 'test other_checks ... ok' 'test checks ... FAILED'; do
    if require_passes "$report" checks 2>/dev/null; then exit 1; fi
done
