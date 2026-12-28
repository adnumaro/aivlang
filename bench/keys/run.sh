#!/bin/bash
# Time the change of every key of a namespace after a leak, and measure its tables, its write-ahead
# log and the memory of the command. Tokens, roles and their history are one run, and records are
# others: with the people in the database, with the file, with the database a millisecond
# away in each direction, and with records of a megabyte. The column "root" has the seconds of the
# other change, before it, which gives the same keys to another root key and touches no record. With
# the people in the database it wraps the row of each of them again.
# It starts one disposable PostgreSQL 19 and removes it. Needs Docker, OTP, jq, openssl.
# Usage: bash bench/keys/run.sh [GRANTS] [RECORDS] [PEOPLE]. AIVK names another Kit.
set -euo pipefail
umask 077
cd "$(dirname "$0")/../.."
kit=${AIVK:-$PWD/bin/aivk}
grants=${1:-1000000}
records=${2:-100000}
persons=${3:-10000}
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_IDENTITY_FILE AIV_TRACE
run=$(mktemp -d)
run=$(cd "$run" && pwd -P)
container='' between=''
finish() {
    if [ -n "$between" ]; then kill "$between" 2>/dev/null || true; fi
    if [ -n "$container" ]; then docker stop "$container" >/dev/null || true; fi
    rm -rf "$run"
}
trap finish EXIT

POSTGRES_PASSWORD=$(openssl rand -hex 32)
login=$(openssl rand -hex 32)
export POSTGRES_PASSWORD
container=$(docker run --pull=never --rm -d -e POSTGRES_PASSWORD -e POSTGRES_DB=keys -p 127.0.0.1::5432 postgres:19-alpine)
port=$(docker port "$container" 5432/tcp | cut -d: -f2)
until docker exec "$container" pg_isready -q -h 127.0.0.1 -d keys; do sleep 1; done
sql() { docker exec -i "$container" psql -X -q -At -v ON_ERROR_STOP=1 -U postgres -d keys "$@"; }
sql -o /dev/null <<SQL
CREATE ROLE deployer LOGIN PASSWORD '$login';
GRANT CREATE ON DATABASE keys TO deployer;
SQL
# Everything here is disposable and never published.
export AIV_ADMIN_DATABASE_URL="postgresql://deployer:$login@127.0.0.1:$port/keys" AIV_PRIVATE_TERMS=none

clock() { perl -MTime::HiRes=time -e 'printf "%.2f", time'; }
size() { sql -c "SELECT coalesce(sum(pg_total_relation_size(c.oid)), 0) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = 'aiv_tx_$1' AND c.relkind = 'r'"; }
wal() { sql -c "SELECT pg_current_wal_lsn() - '0/0'::pg_lsn"; }

measure() {
    local ns=$1 r=$2 g=$3 people=$4 delay=$5 bytes=$6 app=$run/$1 table shape keys
    AIV_TASKS_KEY=$(openssl rand -hex 32)
    export AIV_TASKS_KEY
    export AIV_DATABASE_URL="postgresql://aiv_$ns:$login@127.0.0.1:$port/keys"
    sql -c "CREATE ROLE aiv_$ns LOGIN PASSWORD '$login'" >/dev/null
    mkdir -p "$app" "$run/data"
    cp -R examples/tasks/. "$app"
    sed "s/aiv_tasks/aiv_$ns/" examples/tasks/aiv.toml > "$app/aiv.toml"
    local tables=ledger kind=none
    if [ "$people" = rows ]; then
        tables='keys tokens records grants grant_history ledger'
        "$kit" form web/tasks list=true owned=1000000 --project "$app" >/dev/null
        "$kit" deploy "$app" --postgres "$ns" >/dev/null
        "$kit" grants "$app" --postgres "$ns" --expect 0 >/dev/null
        shape=$(sql -c "SELECT shape FROM aiv_tx_$ns.contract")
        kind=$(sql -c "SELECT kind || ':' || sealed::text FROM aiv_tx_$ns.kinds")
    else
        "$kit" deploy "$app" --postgres "$ns" >/dev/null
        shape=$("$kit" inspect "$app" --json | jq -r .transaction.namespace_shape)
    fi
    keys=$(sql -c "SELECT encode(mark, 'hex') || ':' || encode(sealed, 'hex') FROM aiv_tx_$ns.keys")
    escript bench/keys/rows.escript "$ns" "$shape" "$keys" "$kind" "$r" "$g" "$persons" "$bytes" "$run/data" >/dev/null
    for table in $tables; do
        sql -c "COPY aiv_tx_$ns.$table FROM STDIN" < "$run/data/$table"
        rm "$run/data/$table"
    done
    [ "$people" = file ] || sql -c "INSERT INTO aiv_tx_$ns.people SELECT person, kind, count(*) FROM aiv_tx_$ns.grants WHERE role = 3 GROUP BY 1, 2"
    sql -c 'VACUUM ANALYZE' -c CHECKPOINT
    "$kit" audit "$app" --postgres "$ns" --deep --json | jq -e --argjson r "$r" '.history_rows == $r' >/dev/null
    sed 's/AIV_TASKS_KEY/AIV_OLD_KEY/' "$app/aiv.toml" > "$run/previous.toml"
    sed 's/"v1"/"v2"/' "$app/aiv.toml" > "$run/next.toml"
    mv "$run/next.toml" "$app/aiv.toml"
    local before log start took root
    export AIV_OLD_KEY=$AIV_TASKS_KEY
    AIV_TASKS_KEY=$(openssl rand -hex 32)
    start=$(clock)
    "$kit" migrate "$app" --postgres "$ns" --from "$run/previous.toml" | jq -e '.rows == 0' >/dev/null
    root=$(echo "$(clock) - $start" | bc)
    AIV_OLD_KEY=$AIV_TASKS_KEY
    AIV_TASKS_KEY=$(openssl rand -hex 32)
    # Count the waits in every run. Without a delay the way through costs little.
    local own memory waits
    rm -f "$run/waits" "$run/address"
    mkfifo "$run/address"
    escript bench/keys/delay.escript "$port" "$delay" "$run/waits" > "$run/address" &
    between=$!
    read -r own < "$run/address"
    before=$(size "$ns") log=$(wal) start=$(clock)
    AIV_ADMIN_DATABASE_URL="postgresql://deployer:$login@127.0.0.1:$own/keys" /usr/bin/time -l \
        "$kit" migrate "$app" --postgres "$ns" --from "$run/previous.toml" --leaked >/dev/null 2>"$run/usage"
    took=$(echo "$(clock) - $start" | bc)
    kill -KILL "$between"
    wait "$between" 2>/dev/null || true
    between=''
    # The largest process of the command, which is the one that opens and seals the rows.
    memory=$(awk '/maximum resident/ {print int($1 / 1048576)}' "$run/usage")
    waits=$(awk '{n += $1} END {print n}' "$run/waits")
    printf '%-8s %9s %9s %9s %9s %9s %9s %9s %9s %9s\n' "$ns" "$g" "$r" "$root" "$took" "$waits" \
        "$((before / 1048576))" "$(($(size "$ns") / 1048576))" "$((($(wal) - log) / 1048576))" "$memory"
    "$kit" audit "$app" --postgres "$ns" --deep --json | jq -e --argjson r "$r" '.history_rows == $r' >/dev/null
    if [ "$people" = rows ]; then "$kit" people list "$app" --postgres "$ns" | jq -es --argjson p "$persons" 'length == $p and all(.person != null and .tokens == 1)' >/dev/null; fi
}

echo "run         grants   records      root   seconds     waits tables MB  after MB    WAL MB memory MB"
measure small 10 100 rows 0 1
measure roles 0 "$grants" rows 0 1
measure records "$records" 0 rows 0 1
measure file "$records" 0 file 0 1
measure remote "$((records < 100000 ? records : 100000))" 0 rows 1 1
measure large "$((records < 300 ? records : 300))" 0 rows 0 1000000
