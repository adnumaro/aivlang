#!/bin/sh
# The launcher owns the containers. The load test can only request a crash
# and a restart of one instance through a private temporary directory.
set -eu
umask 077
case "${1:-west}" in
    west|east) AIV_TEST_CRASH=${1:-west} ;;
    *) echo 'Expected west or east.' >&2; exit 64 ;;
esac
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_SHARD
unset AIV_TEST_SHARD_EAST AIV_TEST_SHARD_WEST AIV_DATABASE_URL_EAST AIV_DATABASE_URL_WEST
unset ERL_LIBS ERL_AFLAGS ERL_ZFLAGS
AIV_TEST_MOVES=$(mktemp -d)
healthy=
crashed=
controller=
cleanup() {
    if [ -n "$controller" ]; then
        touch "$AIV_TEST_MOVES/stop"
        wait "$controller" || true
    fi
    for id in "$healthy" "$crashed"; do
        if [ -n "$id" ]; then docker rm -fv "$id" >/dev/null || true; fi
    done
    rm -rf "$AIV_TEST_MOVES"
}
trap cleanup EXIT
POSTGRES_PASSWORD=$(openssl rand -hex 24)
export POSTGRES_PASSWORD
create_primary() {
    # Keep the anonymous data volume through the crash, then remove it on exit.
    docker create -e POSTGRES_PASSWORD -e POSTGRES_USER=aiv -e POSTGRES_DB=aiv_test_kit \
        -p "127.0.0.1:$1:5432" postgres:19-alpine
}
ready() {
    i=0
    until docker exec "$1" pg_isready -q -h 127.0.0.1 -U aiv -d aiv_test_kit; do
        i=$((i + 1))
        if [ "$i" -gt 30 ]; then echo 'PostgreSQL startup timed out.' >&2; exit 1; fi
        sleep 1
    done
}
healthy=$(create_primary '')
docker start "$healthy" >/dev/null
# A dynamically published port can change when Docker restarts a container.
# Pin the chosen node to a free port without connecting to an existing endpoint.
for attempt in 1 2 3 4; do
    port=$((20000 + 0x$(openssl rand -hex 2) % 20000))
    crashed=$(create_primary "$port")
    if docker start "$crashed" >/dev/null; then break; fi
    docker rm -fv "$crashed" >/dev/null
    crashed=
done
test -n "$crashed"
ready "$healthy"
ready "$crashed"
other=$(docker port "$healthy" 5432/tcp | cut -d: -f2)
case "$AIV_TEST_CRASH" in
    west) west_port=$port; east_port=$other ;;
    east) east_port=$port; west_port=$other ;;
esac
AIV_TEST_SHARD_EAST="postgresql://aiv:$POSTGRES_PASSWORD@127.0.0.1:$east_port/aiv_test_kit"
AIV_TEST_SHARD_WEST="postgresql://aiv:$POSTGRES_PASSWORD@127.0.0.1:$west_port/aiv_test_kit"
export AIV_TEST_SHARD_EAST AIV_TEST_SHARD_WEST AIV_TEST_MOVES AIV_TEST_CRASH
unset POSTGRES_PASSWORD
await_marker() {
    until [ -f "$AIV_TEST_MOVES/$1" ]; do
        if [ -f "$AIV_TEST_MOVES/stop" ]; then exit 0; fi
        sleep 0.05
    done
}
(
    await_marker kill
    docker kill --signal KILL "$crashed" >/dev/null
    touch "$AIV_TEST_MOVES/down"
    await_marker restart
    docker start "$crashed" >/dev/null
    ready "$crashed"
    touch "$AIV_TEST_MOVES/ready"
) &
controller=$!
"${CARGO:-cargo}" test -p aivlang --locked --test shard_moves -- --ignored --nocapture --test-threads=1
