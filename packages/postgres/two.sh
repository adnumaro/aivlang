#!/bin/sh
# Compare services whose databases differ in one datum, on a disposable PostgreSQL 19. With `times`
# it takes the time of some requests in place of the comparison.
set -eu
case "${1:-check}" in
    check)
        set -- --skip two::times two::
        if [ -z "${AIV_TEST_PROGRAMS:-}" ] && [ -z "${AIV_TEST_PLAN:-}" ]; then
            echo 'Skipping two::others. No external programs were supplied.'
            set -- "$@" --skip two::others
        elif [ -z "${AIV_TEST_PROGRAMS:-}" ] || [ -z "${AIV_TEST_PLAN:-}" ]; then
            echo 'Supply both AIV_TEST_PROGRAMS and AIV_TEST_PLAN.' >&2
            exit 64
        fi
        ;;
    times) set -- two::times ;;
    *) echo 'Expected check or times.' >&2; exit 64 ;;
esac
unset ERL_LIBS ERL_AFLAGS ERL_ZFLAGS
export POSTGRES_PASSWORD="$(openssl rand -hex 24)"
# A dozen services at once need connections, and the table of the statements needs the counters.
container=$(docker run --rm -d -e POSTGRES_PASSWORD -e POSTGRES_USER=aiv \
    -e POSTGRES_DB=aiv_test_kit -p 127.0.0.1::5432 postgres:19-alpine \
    -c shared_preload_libraries=pg_stat_statements -c max_connections=300)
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
docker exec "$container" psql -X -q -v ON_ERROR_STOP=1 -U aiv -d aiv_test_kit -c 'CREATE EXTENSION pg_stat_statements'
"${CARGO:-cargo}" test -p aivlang --locked --test people_postgres -- --ignored --nocapture --test-threads=2 "$@"
