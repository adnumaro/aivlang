#!/bin/sh
# Use the same public fixture for both Kit versions. The listener creates
# a temporary PostgreSQL 19 server and removes its directory on shutdown.
set -eu
umask 077
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_SHARD
run=$(mktemp -d)
pid=
finish_review() {
    if [ -n "$pid" ]; then kill -TERM "$pid" 2>/dev/null || true; wait "$pid" || true; fi
    rm -rf "$run"
}
trap finish_review EXIT
cp -R examples/documents/aiv.toml examples/documents/src examples/documents/contracts "$run"
for form in "$run"/contracts/collections/*.aivf; do
    "${AIVK:-bin/aivk}" form "collections/$(basename "$form" .aivf)" limit=128 rooms=false --project "$run"
done
"${AIVK:-bin/aivk}" dev "$run" > "$run/ready" &
pid=$!
i=0
while ! test -s "$run/ready"; do
    kill -0 "$pid"
    i=$((i + 1))
    test "$i" -lt 60
    sleep 1
done
getval() { jq -er ".$1" "$run/ready"; }
owner=$(getval owner)
editor=$(getval editor)
member=$(getval member)
url=$(getval url)
case "$url" in http://127.0.0.1:*/projects/demo) ;; *) exit 5;; esac
client() { curl -q --noproxy '*' -sfS --max-time 12 --config "$@"; }
client "$owner" -X PUT "$url" -d '{"id":"init","version":0,"value":{"title":"Trial"}}' |jq -e '.version==1'
for id in $(seq -w 1 101); do
    jq -nc --arg id "$id" '{id:"new",version:0,changes:[{collection:"flows",put:{id:$id,name:"Book"}},{collection:"nodes",put:{id:"a",flow:$id,text:("x"*786432),speaker:null}}]}' > "$run/post"
    client "$editor" "$url/flows/$id/changes" --data-binary @"$run/post" -o "$run/added" -w "write $id %{http_code} %{time_total}\n"
    jq -e '.version == 1' "$run/added" >/dev/null
done
echo '101 documents committed via the development editor without rooms'
for n in 1 20 100 100 20 1 20 1 100 1 100 20 20 100 1 100 1 20 20 1 100; do
    client "$member" "$url/flows?limit=$n" -o "$run/response" -w "$n entries: %{http_code} %{time_total} s %{size_download} B\n"
    jq -e --argjson n "$n" '
      .items == [range(1; $n+1) | {id: (("00"+tostring)[-3:]), version:1}]
      and .next==.items[-1].id' "$run/response" >/dev/null
done
client "$member" "$url/flows?limit=100&after=100" | jq -e '.items==[{"id":"101","version":1}] and .next==null'
kill -TERM "$pid"
wait "$pid"
pid=
test ! -e "$owner" && test ! -e "$editor" && test ! -e "$member"
echo 'Final page checked. Credentials removed.'
