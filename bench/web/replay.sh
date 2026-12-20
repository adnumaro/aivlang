#!/bin/sh
# Replay the frozen author's project through the same deployment as the task demo.
set +x
set -eu
umask 077
demo=bench/web/parcels
. packages/postgres/web-demo.sh

url=${base}parcels/demo
create='{"id":"create","version":0,"value":{"weight":1001,"destination":"Paris","notes":"private-quote"}}'
probe() {
    clientfile="$work/$1.curl"
    expected=$2
    shift 2
    actual=$(curl -q --config "$clientfile" --no-fail -o "$work/body" -w '%{http_code}' "$@")
    if [ "$actual" != "$expected" ]; then echo "expected=$expected actual=$actual"; exit 1; fi
}
probe owner 403 --request PUT --data '{"id":"bad","version":0,"value":{"weight":0,"destination":"Paris","notes":"note"}}' "$url"
probe owner 403 --request PUT --data '{"id":"bad","version":0,"value":{"weight":1,"destination":"","notes":"note"}}' "$url"
probe member 403 --request PUT --data "$create" "$url"
probe owner 200 --request PUT --data "$create" "$url"
jq -e '. == {"commit":true,"id":"create","key":"demo","version":1}' "$work/body" >/dev/null
probe member 200 "$url"
jq -e '. == {"key":"demo","version":1,"value":{"weight":1001,"destination":"Paris"}}' "$work/body" >/dev/null
probe owner 200 "$url"
jq -e '.value.notes=="private-quote"' "$work/body" >/dev/null
probe member 422 --data '{"rate":0}' "$url/quote"
jq -e '.error.field=="rate" and .version==1' "$work/body" >/dev/null
probe member 422 --data '{"rate":-1}' "$url/quote"
probe member 400 --data '{"rate":4,"weight":1}' "$url/quote"
probe member 200 --data '{"rate":19}' "$url/quote"
jq -e '. == {"key":"demo","version":1,"value":{"price":38}}' "$work/body" >/dev/null
probe owner 403 --request PUT --data '{"id":"change","version":1,"value":{"weight":1000,"destination":"Berlin","notes":"note"}}' "$url"
probe owner 200 --request PUT --data "$create" "$url"
rows=$(docker exec "$container" psql -XAt -U aiv -d tasks -c 'SELECT count(*) FROM aiv_tx_tasks.ledger')
test "$rows" = 1
echo 'Passed 12 HTTP requests and one independent PostgreSQL row check.'
