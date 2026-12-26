#!/bin/bash
# Count what a service sends to PostgreSQL for each kind of request, with its people in the
# file of the operator and with its people in the database, and time a read and a write.
# It starts one disposable PostgreSQL 19 and removes it. Needs Docker, OTP, curl, jq, openssl.
# Usage: bash bench/grants/run.sh [REQUESTS]. AIVK names another Kit.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
kit=${AIVK:-$PWD/bin/aivk}
times=${1:-200}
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
GRANT CREATE ON DATABASE grants TO deployer;
ALTER SYSTEM SET log_line_prefix = '%u ';
SELECT pg_reload_conf();
SQL
AIV_ADMIN_DATABASE_URL="postgresql://deployer:$login@127.0.0.1:$port/grants"
AIV_TASKS_KEY=$(random)
alice=$(random)
bob=$(random)
# Everything here is disposable and never published.
export AIV_ADMIN_DATABASE_URL AIV_TASKS_KEY AIV_PRIVATE_TERMS=none
printf 'header = "Authorization: Bearer %s"\nheader = "Content-Type: application/json"\n' "$alice" > "$run/alice"

value() { jq -nc --arg id "$1" --arg status "$2" '{id:$id,value:{title:"Task",status:$status,effort:3,notes:"n"}}'; }
ask() { curl -q --noproxy '*' -sfS --max-time 12 --config "$run/alice" "$@"; }

serve() {
    mode=$1
    app=$run/$mode
    cp -R examples/tasks/. "$app"
    sed "s/aiv_tasks/aiv_$mode/" examples/tasks/aiv.toml > "$app/aiv.toml"
    "$kit" form web/tasks list=true owned=$2 --project "$app" >/dev/null
    export AIV_DATABASE_URL="postgresql://aiv_$mode:$login@127.0.0.1:$port/grants"
    if [ "$mode" = rows ]; then
        "$kit" form access/task share.by=owner --project "$app" >/dev/null
        "$kit" deploy "$app" --postgres "$mode" --people-in-database >/dev/null
        "$kit" grants "$app" --postgres "$mode" --expect 0 >/dev/null
        sha "$alice" | "$kit" people add alice "$app" --postgres "$mode" >/dev/null
        sha "$bob" | "$kit" people add bob "$app" --postgres "$mode" >/dev/null
        unset AIV_IDENTITY_FILE
    else
        "$kit" deploy "$app" --postgres "$mode" >/dev/null
        jq -nc --arg ns "$mode" --arg policy "$("$kit" inspect "$app" --json | jq -r .access.policy)" \
            --arg a "$(sha "$alice")" --arg s "$(random)" \
            '{namespace:$ns,policy:$policy,tokens:{($a):$s},owners:[$s]}' > "$run/directory"
        export AIV_IDENTITY_FILE=$run/directory
        "$kit" grants "$app" --postgres "$mode" --expect 0 >/dev/null
    fi
    # A named pipe gives the address without a wait.
    mkfifo "$run/$mode.address"
    "$kit" serve "$app" --postgres "$mode" --port 0 > "$run/$mode.address" 2>"$run/$mode.error" &
    pid=$!
    read -r address < "$run/$mode.address"
    url=${address%/}/tasks
}

# Median of the total time that curl reports, in milliseconds.
median() { sort -n | awk '{a[NR]=$1} END {printf "%.1f", 1000 * a[int((NR + 1) / 2)]}'; }

# The log has a line for the execution of each statement, and one for the parse if the
# connection did not know it. The client waits once for each of them. Every kind of request
# has run once before, as in a service that has been running for a while.
count() {
    local name=$1 from parse execute
    shift
    from=$(docker logs "$container" 2>&1 | wc -l)
    "$@" >/dev/null
    sleep 0.3
    docker logs "$container" 2>&1 | tail -n "+$((from + 1))" | grep "^aiv_$mode LOG:  duration" > "$run/log" || true
    parse=$(grep -c ' parse ' "$run/log" || true)
    execute=$(grep -c ' execute ' "$run/log" || true)
    printf '%-6s %-22s %10s %10s\n' "$mode" "$name" "$execute" "$((parse + execute))"
}

echo "mode   request                statements      waits"
for mode in file rows; do
    sql -c 'ALTER SYSTEM SET log_min_duration_statement = -1' -c 'SELECT pg_reload_conf()' >/dev/null
    serve "$mode" 30
    for n in $(seq 1 20); do
        ask "$url" --data "$(value "c$n" Open)" > "$run/made"
        jq -r .key "$run/made" >> "$run/$mode.keys"
    done
    key=$(head -1 "$run/$mode.keys")
    for _ in $(seq 1 "$times"); do ask "$url/$key" -o /dev/null -w '%{time_total}\n'; done | median > "$run/$mode.read"
    # Each write finishes one task, so the sample has at most the 20 records.
    n=0
    while read -r own; do
        n=$((n + 1))
        [ "$n" -gt 1 ] || continue
        [ "$n" -lt 20 ] || continue
        ask -X PUT "$url/$own" --data "$(value "w$n" Done | jq -c '.version=1')" -o /dev/null -w '%{time_total}\n'
    done < "$run/$mode.keys" | median > "$run/$mode.write"
    sql -c 'ALTER SYSTEM SET log_min_duration_statement = 0' -c 'SELECT pg_reload_conf()' >/dev/null
    sleep 0.5
    ask "$url/$key" >/dev/null
    ask "$url?limit=20" >/dev/null
    if [ "$mode" = rows ]; then
        ask "$url/$key/people" --data '{"person":"bob","role":"member"}' >/dev/null
        ask "$url/$key/people" >/dev/null
        ask "$url/$key/people" --data '{"person":"bob","role":"none"}' >/dev/null
    fi
    count read ask "$url/$key"
    count write ask -X PUT "$url/$key" --data "$(value w1 Done | jq -c '.version=1')"
    count "write, repeated" ask -X PUT "$url/$key" --data "$(value w1 Done | jq -c '.version=1')"
    count create ask "$url" --data "$(value new Open)"
    count "list of 20" ask "$url?limit=20"
    if [ "$mode" = rows ]; then
        count share ask "$url/$key/people" --data '{"person":"bob","role":"member"}'
        count "who has it" ask "$url/$key/people"
        count revoke ask "$url/$key/people" --data '{"person":"bob","role":"none"}'
    fi
    kill "$pid"
    wait "$pid" 2>/dev/null || true
    pid=''
done
echo
echo "mode   median read ms  median write ms, one client with a new connection for each request"
for mode in file rows; do
    printf '%-6s %14s %16s\n' "$mode" "$(cat "$run/$mode.read")" "$(cat "$run/$mode.write")"
done
