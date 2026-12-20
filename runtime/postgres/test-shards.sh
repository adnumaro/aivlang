#!/bin/sh
# Always run against two new independent servers on random loopback ports.
set -eu
unset AIV_TEST_DATABASE_URL AIV_TEST_SECOND_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL
unset AIV_DATABASE_SHARDS AIV_ADMIN_DATABASE_SHARDS AIV_IDENTITY_FILE AIV_TRACE
. runtime/postgres/env

east=
west=
cleanup() {
    for server in "$east" "$west"; do
        if [ -n "$server" ]; then
            docker stop "$server" >/dev/null || true
        fi
    done
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

start_server() {
    docker run --rm -d -e POSTGRES_PASSWORD -e POSTGRES_USER=aiv -e POSTGRES_DB=aiv_test_kit \
        -p 127.0.0.1::5432 postgres:19-alpine
}
server_url() {
    i=0
    until docker exec "$1" pg_isready -q -h 127.0.0.1 -U aiv -d aiv_test_kit; do
        i=$((i + 1))
        if [ "$i" -gt 30 ]; then echo 'PostgreSQL startup timed out.' >&2; exit 1; fi
        sleep 1
    done
    port=$(docker port "$1" 5432/tcp | cut -d: -f2)
    test -n "$port"
    printf '%s' "postgresql://aiv:$POSTGRES_PASSWORD@127.0.0.1:$port/aiv_test_kit"
}

POSTGRES_PASSWORD=$(openssl rand -hex 24)
export POSTGRES_PASSWORD
east=$(start_server)
AIV_TEST_DATABASE_URL=$(server_url "$east")
POSTGRES_PASSWORD=$(openssl rand -hex 24)
west=$(start_server)
AIV_TEST_SECOND_DATABASE_URL=$(server_url "$west")
unset POSTGRES_PASSWORD
export AIV_TEST_DATABASE_URL AIV_TEST_SECOND_DATABASE_URL
"${CARGO:-cargo}" test --locked --test access_postgres web::related::documents::shards:: \
    -- --ignored --test-threads=1 --nocapture
