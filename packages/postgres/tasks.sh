#!/bin/sh
# A private, disposable PostgreSQL cluster and two loopback clients.
set +x
set -eu
umask 077
if [ "$#" -gt 1 ] || { [ "$#" -eq 1 ] && [ "$1" != --check ]; }; then
    echo 'Usage: sh packages/postgres/tasks.sh [--check]' >&2
    exit 64
fi
demo=examples/tasks
. packages/postgres/web-demo.sh
url=${base}tasks/demo
create='{"id":"create","version":0,"value":{"title":"Build shelves","status":"Open","effort":9,"notes":"Owner only"}}'
estimate='{"hours_per_day":4}'
if [ "$#" -eq 1 ]; then
    # Race identical requests for the first revision. Check the physical
    # history independently of the replies before reading the projection.
    clients=
    for i in 1 2 3 4 5 6 7 8; do
        curl -q --config "$work/owner.curl" --request PUT --data "$create" "$url" > "$work/receipt.$i" &
        clients="$clients $!"
    done
    failed=0
    for pid in $clients; do wait "$pid" || failed=1; done
    test "$failed" -eq 0
    jq -se 'length == 8 and all(. == {"commit":true,"id":"create","key":"demo","version":1})' "$work"/receipt.* >/dev/null
    rows=$(docker exec "$container" psql -XAt -U aiv -d tasks -c 'SELECT count(*) FROM aiv_tx_tasks.ledger')
    test "$rows" = 1
    curl -q --config "$work/member.curl" "$url" > "$work/reply"
    jq -e '. == {"key":"demo","version":1,"value":{"title":"Build shelves","status":"Open","effort":9}}' "$work/reply" >/dev/null
    curl -q --config "$work/member.curl" --data "$estimate" "$url/estimate" > "$work/reply"
    jq -e '. == {"key":"demo","version":1,"value":{"days":3,"completed":false}}' "$work/reply" >/dev/null
    echo 'Eight identical writes, one stored revision. Member view and estimate verified.'
    exit 0
fi
cat <<COMMANDS
Task service running at $url
Run these commands in order in another terminal. Keep the two curl files private.

curl -q --config "$work/owner.curl" --request PUT --data '$create' "$url"
curl -q --config "$work/owner.curl" "$url"
curl -q --config "$work/member.curl" "$url"
curl -q --config "$work/member.curl" --data '$estimate' "$url/estimate"

Press Ctrl-C here to remove the service, database and temporary files.
COMMANDS
wait "$server"
