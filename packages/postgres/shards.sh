#!/bin/sh
# Always isolate each primary, even when the caller has database credentials.
set -eu
case "${1:-check}" in
    check) suite=shards ;;
    load) suite=shard_load ;;
    moves) suite=rebalance ;;
    *) echo 'Expected check, moves or load.' >&2; exit 64 ;;
esac
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_SHARD
unset ERL_LIBS ERL_AFLAGS ERL_ZFLAGS
east=
west=
cleanup_shards() {
    if [ -n "$east" ]; then docker stop "$east" >/dev/null || true; fi
    if [ -n "$west" ]; then docker stop "$west" >/dev/null || true; fi
}
trap cleanup_shards EXIT
start_primary() {
    docker run --rm -d -e POSTGRES_PASSWORD -e POSTGRES_USER=aiv \
        -e POSTGRES_DB=aiv_test_kit -p 127.0.0.1::5432 postgres:19-alpine
}
primary_url() {
    port=$(docker port "$1" 5432/tcp | cut -d: -f2)
    i=0
    until docker exec "$1" pg_isready -q -h 127.0.0.1 -U aiv -d aiv_test_kit; do
        i=$((i + 1))
        if [ "$i" -gt 30 ]; then echo 'PostgreSQL startup timed out.' >&2; exit 1; fi
        sleep 1
    done
    printf '%s' "postgresql://aiv:$POSTGRES_PASSWORD@127.0.0.1:$port/aiv_test_kit"
}
POSTGRES_PASSWORD=$(openssl rand -hex 24)
export POSTGRES_PASSWORD
east=$(start_primary)
west=$(start_primary)
AIV_TEST_SHARD_EAST=$(primary_url "$east")
AIV_TEST_SHARD_WEST=$(primary_url "$west")
export AIV_TEST_SHARD_EAST AIV_TEST_SHARD_WEST
unset POSTGRES_PASSWORD
set -- --test "$suite"
if [ "$suite" = rebalance ]; then set -- "$@" --test transfer --test move_rooms; fi
"${CARGO:-cargo}" test -p aivlang --locked "$@" -- --ignored --nocapture --test-threads=1
