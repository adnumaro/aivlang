#!/bin/sh
# Use a caller-designated test database or a disposable loopback-only cluster.
set -eu
if [ "$#" -ne 0 ]; then
    if [ "$#" -ne 4 ] || [ "$1" != "--observe" ]; then
        echo 'Expected --observe FILE PROGRAM_SHA256 CASES_SHA256.' >&2
        exit 64
    fi
    unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL
fi
. runtime/postgres/env
if [ -z "${AIV_TEST_DATABASE_URL:-}" ]; then
    export POSTGRES_PASSWORD="$(openssl rand -hex 24)"
    test -n "$POSTGRES_PASSWORD"
    container=$(docker run --rm -d -e POSTGRES_PASSWORD -e POSTGRES_USER=aiv \
        -e POSTGRES_DB=aiv_test_kit -p 127.0.0.1::5432 postgres:19-alpine)
    trap 'docker stop "$container" >/dev/null' EXIT
    port=$(docker port "$container" 5432/tcp | cut -d: -f2)
    export AIV_TEST_DATABASE_URL="postgresql://aiv:$POSTGRES_PASSWORD@127.0.0.1:$port/aiv_test_kit"
    unset POSTGRES_PASSWORD
    i=0
    until docker exec "$container" pg_isready -q -h 127.0.0.1 -U aiv -d aiv_test_kit; do
        i=$((i + 1))
        if [ "$i" -gt 30 ]; then echo 'PostgreSQL startup timed out.' >&2; exit 1; fi
        sleep 1
    done
fi
export AIV_DATABASE_URL="$AIV_TEST_DATABASE_URL"
export INSTA_UPDATE=no
if [ "$#" -ne 0 ]; then
    export AIV_OBSERVER_CASES="$2"
    export AIV_OBSERVER_PROGRAM_SHA="$3"
    export AIV_OBSERVER_CASE_SHA="$4"
    "${CARGO:-cargo}" test --workspace --locked --test access_postgres -- --ignored --exact observer::run_cases --nocapture
    exit
fi
"${CARGO:-cargo}" test --workspace --locked --no-fail-fast
