#!/bin/bash
# Count what a service sends to PostgreSQL for each kind of request, and time it: one kind of
# record with its people in the file of the operator, the same with its people in the database,
# and the shop of the examples with four kinds.
# It starts one disposable PostgreSQL 19 and removes it. Needs Docker, OTP, curl, jq, openssl.
# Usage: bash bench/grants/run.sh [REQUESTS]. AIVK names another Kit.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
kit=${AIVK:-$PWD/bin/aivk}
times=${1:-100}
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_IDENTITY_FILE AIV_TRACE
run=$(mktemp -d)
run=$(cd "$run" && pwd -P)
container='' pid=''
finish() {
    if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; fi
    if [ -n "$container" ]; then docker stop "$container" >/dev/null || true; fi
    rm -rf "$run"
}
trap finish EXIT
random() { openssl rand -hex 32; }
sha() { printf %s "$1" | shasum -a 256 | cut -c1-64; }

POSTGRES_PASSWORD=$(random)
login=$(random)
export POSTGRES_PASSWORD
container=$(docker run --pull=never --rm -d -e POSTGRES_PASSWORD -e POSTGRES_DB=grants -p 127.0.0.1::5432 postgres:19-alpine)
port=$(docker port "$container" 5432/tcp | cut -d: -f2)
until docker exec "$container" pg_isready -q -h 127.0.0.1 -d grants; do sleep 1; done
sql() { docker exec -i "$container" psql -X -q -v ON_ERROR_STOP=1 -U postgres -d grants "$@"; }
sql -o /dev/null <<SQL
CREATE ROLE deployer LOGIN PASSWORD '$login';
CREATE ROLE aiv_file LOGIN PASSWORD '$login';
CREATE ROLE aiv_rows LOGIN PASSWORD '$login';
CREATE ROLE aiv_shop LOGIN PASSWORD '$login';
GRANT CREATE ON DATABASE grants TO deployer;
ALTER SYSTEM SET log_line_prefix = '%u ';
SELECT pg_reload_conf();
SQL
AIV_ADMIN_DATABASE_URL="postgresql://deployer:$login@127.0.0.1:$port/grants"
AIV_TASKS_KEY=$(random)
AIV_SHOP_KEY=$(random)
alice=$(random)
bob=$(random)
# Everything here is disposable and never published.
export AIV_ADMIN_DATABASE_URL AIV_TASKS_KEY AIV_SHOP_KEY AIV_PRIVATE_TERMS=none
for who in alice bob; do
    printf 'header = "Authorization: Bearer %s"\nheader = "Content-Type: application/json"\n' "${!who}" > "$run/$who"
done

task() { jq -nc --arg id "$1" --arg status "$2" '{id:$id,value:{title:"Task",status:$status,effort:3,notes:"n"}}'; }
tea() { jq -nc --arg id "$1" --argjson price "$2" '{id:$id,value:{shop:"main",name:"Tea",price:$price,cost:1,sale:"Selling"}}'; }
# Alice keeps the shop and owns the tasks. Bob buys.
by() { local who=$1; shift; curl -q --noproxy '*' -sfS --max-time 12 --config "$run/$who" "$@"; }
ask() { by alice "$@"; }

serve() {
    mode=$1
    app=$run/$mode
    local example=tasks
    [ "$mode" != shop ] || example=shop
    cp -R "examples/$example/." "$app"
    sed "s/aiv_$example/aiv_$mode/" "examples/$example/aiv.toml" > "$app/aiv.toml"
    export AIV_DATABASE_URL="postgresql://aiv_$mode:$login@127.0.0.1:$port/grants"
    unset AIV_IDENTITY_FILE
    case $mode in
        file) "$kit" form web/tasks list=true --project "$app" >/dev/null ;;
        rows)
            "$kit" form web/tasks list=true owned=1000 --project "$app" >/dev/null
            "$kit" form access/task share.by=owner --project "$app" >/dev/null
            ;;
    esac
    "$kit" deploy "$app" --postgres "$mode" >/dev/null
    if [ "$mode" = file ]; then
        jq -nc --arg ns "$mode" --arg policy "$("$kit" inspect "$app" --json | jq -r .access.policy)" \
            --arg a "$(sha "$alice")" --argjson n "$((times + 1))" \
            '{namespace:$ns,policy:$policy,tokens:{($a):"alice"},records:([range($n)|{key:"t\(.)",value:{owner:"alice",members:[],editors:[],revision:0,approvals:[]}}]|from_entries)}' > "$run/directory"
        export AIV_IDENTITY_FILE=$run/directory
    fi
    "$kit" grants "$app" --postgres "$mode" --expect 0 >/dev/null
    if [ "$mode" != file ]; then
        for who in alice bob; do
            sha "${!who}" | "$kit" people add "$who" "$app" --postgres "$mode" >/dev/null
        done
    fi
    [ "$mode" != shop ] || "$kit" people own alice shop=main "$app" --postgres shop >/dev/null
    start
}

start() {
    # A named pipe gives the address without a wait.
    rm -f "$run/$mode.address"
    mkfifo "$run/$mode.address"
    "$kit" serve "$app" --postgres "$mode" --port 0 > "$run/$mode.address" 2>"$run/$mode.error" &
    pid=$!
    read -r address < "$run/$mode.address"
    url=${address%/}
}

# Median of the total time that curl reports, in milliseconds.
median() { sort -n | awk '{a[NR]=$1} END {printf "%.1f", 1000 * a[int((NR + 1) / 2)]}'; }

# The log has a line for the execution of each statement, and one for the parse if the
# connection did not know it. The client waits once for each of them. Every kind of request
# has run before, as in a service that has been running for a while.
# The request gets a number. Number 0 is counted, and the ones after it are timed.
line() {
    local name=$1 from parse execute i
    shift
    for i in $(seq 1 "$times"); do "$@" "$i" -o "$run/made" -w '%{time_total}\n'; done | median > "$run/median"
    sql -c 'ALTER SYSTEM SET log_min_duration_statement = 0' -c 'SELECT pg_reload_conf()' >/dev/null
    sleep 0.3
    from=$(docker logs "$container" 2>&1 | wc -l)
    "$@" 0 -o "$run/made"
    sleep 0.3
    docker logs "$container" 2>&1 | tail -n "+$((from + 1))" | grep "^aiv_$mode LOG:  duration" > "$run/log" || true
    sql -c 'ALTER SYSTEM SET log_min_duration_statement = -1' -c 'SELECT pg_reload_conf()' >/dev/null
    parse=$(grep -c ' parse ' "$run/log" || true)
    execute=$(grep -c ' execute ' "$run/log" || true)
    printf '%-6s %-34s %10s %6s %11s\n' "$mode" "$name" "$execute" "$((parse + execute))" "$(cat "$run/median")"
}
made() { jq -r .key "$run/made"; }

echo "mode   request                            statements  waits   median ms"
for mode in file rows; do
    serve "$mode"
    if [ "$mode" = file ]; then
        create() { local n=$1; shift; ask -X PUT "$url/tasks/t$n" --data "$(task "c$n" Open | jq -c '.version=0')" "$@"; }
        own() { echo "t$1"; }
    else
        create() { local n=$1; shift; ask "$url/tasks" --data "$(task "c$n" Open)" "$@"; made > "$run/key$n"; }
        own() { cat "$run/key$1"; }
    fi
    finish_one() { local n=$1; shift; ask -X PUT "$url/tasks/$(own "$n")" --data "$(task "w$n" Done | jq -c '.version=1')" "$@"; }
    read_one() { shift; ask "$url/tasks/$(own 1)" "$@"; }
    list() { shift; ask "$url/tasks?limit=20" "$@"; }
    line create create
    line read read_one
    line write finish_one
    line "write, repeated" finish_one
    line "list of 20" list
    if [ "$mode" = rows ]; then
        share() { local role=member; [ $(($1 % 2)) = 0 ] || role=editor; shift; ask "$url/tasks/$(own 1)/people" --data "{\"person\":\"bob\",\"role\":\"$role\"}" "$@"; }
        people() { shift; ask "$url/tasks/$(own 1)/people" "$@"; }
        line share share
        line "who has it" people
    fi
    kill "$pid"
    wait "$pid" 2>/dev/null || true
    pid=''
done

serve shop
ask -X PUT "$url/shops/main" --data '{"id":"start","version":0,"value":{"name":"Tea","open":true}}' >/dev/null
create() { local n=$1; shift; ask "$url/products" --data "$(tea "c$n" 5)" "$@"; made > "$run/product$n"; }
read_one() { shift; ask "$url/products/$(cat "$run/product1")" "$@"; }
# Each one is a version of the same product.
write() { local v=$(($1 == 0 ? times + 1 : $1)); shift; ask -X PUT "$url/products/$(cat "$run/product1")" --data "$(tea "w$v" "$v" | jq -c --argjson v "$v" '.version=$v')" "$@"; }
list() { shift; ask "$url/products?within=main&limit=20" "$@"; }
line "create in the shop, by the staff" create
# Several people of the staff add a product at the same moment, all to this one shop.
for people in 1 4 8; do
    for i in $(seq 1 "$times"); do tea "at$people-$i" 5 > "$run/at$i"; done
    seq 1 "$times" | xargs -P "$people" -I '{}' curl -q --noproxy '*' -sfS --max-time 12 --config "$run/alice" \
        --data @"$run/at{}" -o /dev/null -w '%{time_total}\n' "$url/products" > "$run/times"
    [ "$(wc -l < "$run/times" | tr -d ' ')" = "$times" ]
    printf '%-6s %-34s %10s %6s %11s\n' shop "create in the shop, $people at once" - - "$(median < "$run/times")"
done
line "read, by the staff" read_one
line "write, by the staff" write
line "list of 20, by the staff" list
by bob "$url/carts" --data '{"id":"cart","input":{"shop":"main"}}' > "$run/made"
cart=$(made)
# The cart gets five products first. Each number after that puts one of them in anew.
into() { local v=$1; shift; by bob "$url/carts/$cart/put" --data "{\"id\":\"p$v\",\"version\":$v,\"input\":{\"product\":\"$(cat "$run/product$((v % 5 + 1))")\",\"count\":2}}" "$@"; }
for v in 1 2 3 4 5; do into "$v" >/dev/null; done
put() { local v=$(($1 == 0 ? times + 6 : $1 + 5)); shift; into "$v" "$@"; }
place() { local n=$1; shift; by bob "$url/orders" --data "{\"id\":\"o$n\",\"input\":{\"cart\":\"$cart\"}}" "$@"; made > "$run/order"; }
order() { shift; by bob "$url/orders/$(cat "$run/order")" "$@"; }
orders() { shift; by bob "$url/orders?limit=20" "$@"; }
line "put into the cart" put
line "order.place, five products" place
line "read an order, by its customer" order
line "list of 20 orders, by the customer" orders
page() { local path=$1; shift 2; by bob "$url$path" "$@"; }
line "page with 20 products" page /
line "page of the cart" page /cart/
sales() { shift; ask "$url/desk/orders/" "$@"; }
line "page with 20 orders, for the staff" sales
[ "$(grep -o '<button>' "$run/made" | wc -l | tr -d ' ')" = 1 ]
# The same page with two buttons for each order. The host runs the operation of each one first.
kill "$pid"
wait "$pid" 2>/dev/null || true
awk '/^sale found/ { print "sale found order.Found = html.li([html.a(Receipt(found.key), called(found.value)), html.text(staged(found.value.stage)), html.button(Send(found.key), [html.text(\"Sent\")]), html.button(Cancel(found.key), [html.text(\"Cancel\")])])"; next } { print }' \
    "$app/src/site.aivl" > "$run/site" && cp "$run/site" "$app/src/site.aivl"
start
line "the same with 40 buttons" sales
[ "$(grep -o '<button>' "$run/made" | wc -l | tr -d ' ')" = 41 ]
echo
echo "One client, with a new connection for each request. The median is of $times requests."
