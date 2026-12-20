#!/bin/sh
# Exercise the saved stock service. Keep the observer outside the author's project.
set +x
set -eu
umask 077
case "${1:-}" in
    --first-pass) demo=bench/web/stock-d ;;
    '') demo=bench/web/stock ;;
    *) exit 64 ;;
esac
echo "Checking $demo"
. packages/postgres/web-demo.sh

url=${base}stock/demo
count=0
probe() {
    count=$((count + 1))
    clientfile="$work/$1.curl"
    expected=$2
    shift 2
    actual=$(curl -q --config "$clientfile" --no-fail -o "$work/body" -w '%{http_code}' "$@")
    if [ "$actual" != "$expected" ]; then echo "probe=$count expected=$expected actual=$actual"; exit 1; fi
}
write() {
    probe "$1" "$2" --request PUT --data "{\"id\":\"$3\",\"version\":$4,\"value\":{\"name\":\"$5\",\"units\":$6,\"cost\":$7}}" "$url"
}
quote() {
    probe member 200 --data "{\"amount\":$1}" "$url/quote"
    jq -e --argjson v "$2" --argjson ok "$3" --argjson n "$4" \
      '. == {key:"demo",version:$v,value:{available:$ok,left:$n}}' "$work/body" >/dev/null
}
write owner 403 empty 0 '' 5 17
write owner 403 negative 0 pen -1 17
write owner 403 free 0 pen 5 0
write owner 403 cost 0 pen 5 -1
write member 403 forged 0 pen 5 17
write owner 200 first 0 pen 5 17
jq -e '. == {commit:true,id:"first",key:"demo",version:1}' "$work/body" >/dev/null
probe member 200 "$url"
jq -e '. == {key:"demo",version:1,value:{name:"pen",units:5}}' "$work/body" >/dev/null
probe owner 200 "$url"
jq -e '.value.cost == 17' "$work/body" >/dev/null
quote 3 1 true 2
quote 5 1 true 0
quote 6 1 false 5
for amount in -1 0; do
    probe member 422 --data "{\"amount\":$amount}" "$url/quote"
    jq -e '. == {key:"demo",version:1,error:{field:"amount"}}' "$work/body" >/dev/null
done
probe member 400 --data '{"amount":1,"cost":1}' "$url/quote"
write owner 403 rename 1 pencil 2 17
write owner 403 reprice 1 pen 2 19
write owner 403 underflow 1 pen -1 17
write member 403 edit 1 pen 2 17
write owner 200 deplete 1 pen 0 17
write owner 200 deplete 1 pen 0 17
quote 1 2 false 0
write owner 200 refill 2 pen 10 17
quote 7 3 true 3
rows=$(docker exec "$container" psql -XAt -U aiv -d tasks -c 'SELECT count(*) FROM aiv_tx_tasks.ledger')
test "$rows" = 3
echo "Passed $count HTTP requests and one independent PostgreSQL row check."

# Separate from the original author score. Compete for one new revision.
clients=
for n in 11 12 13 14 15 16 17 18; do
    printf '{"id":"race%s","version":3,"value":{"name":"pen","units":%s,"cost":17}}' \
        "$n" "$n" > "$work/write.$n"
    curl -q --config "$work/owner.curl" --no-fail -o "$work/body.$n" -w '%{http_code}' \
        --request PUT --data-binary "@$work/write.$n" "$url" > "$work/status.$n" &
    clients="$clients $!"
done
failed=0
for pid in $clients; do wait "$pid" || failed=1; done
test "$failed" -eq 0
winner=
for n in 11 12 13 14 15 16 17 18; do
    case "$(cat "$work/status.$n")" in
        200)
            test -z "$winner"
            winner=$n
            jq -e --arg id "race$n" '. == {commit:true,id:$id,key:"demo",version:4}' "$work/body.$n" >/dev/null ;;
        403) jq -e '. == {error:"denied"}' "$work/body.$n" >/dev/null ;;
        *) echo "Unexpected response for writer $n" >&2; exit 1 ;;
    esac
done
test -n "$winner"
write member 403 "race$winner" 3 pen "$winner" 17
write owner 403 "race$winner" 3 pen 99 17
write owner 200 "race$winner" 3 pen "$winner" 17
jq -se '.[0] == .[1]' "$work/body" "$work/body.$winner" >/dev/null
probe member 200 "$url"
jq -e --argjson n "$winner" '. == {key:"demo",version:4,value:{name:"pen",units:$n}}' "$work/body" >/dev/null
rows=$(docker exec "$container" psql -XAt -U aiv -d tasks -c 'SELECT count(*) FROM aiv_tx_tasks.ledger')
test "$rows" = 4
echo 'Eight competing updates, one accepted. Verified owner retry, denied substitutions and one new row.'
