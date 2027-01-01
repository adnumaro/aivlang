#!/bin/sh
# Stream a real physical copy over a private shared container network.
# Docker exposes the three endpoints only on the local loopback interface.
set -eu
umask 077
export AIV_PRIVATE_TERMS=none
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_SHARD
unset ERL_LIBS ERL_AFLAGS ERL_ZFLAGS
export ERL_FLAGS="+S 1:1 +A 1"
kit="$PWD/bin/aivk"
work=$(mktemp -d)
app="$work/app"
nonce=$(openssl rand -hex 8)
east=
west=
replica=
pid=
stop_service() {
    if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; wait "$pid" || true; pid=; fi
}
finish() {
    stop_service
    for id in "$replica" "$east" "$west"; do
        if [ -n "$id" ]; then docker stop -t 2 "$id" >/dev/null 2>&1 || true; fi
    done
    rm -rf "$work"
}
trap finish EXIT
mkdir -p "$app/src"
cp examples/documents/src/*.aivl "$app/src/"
cp -R examples/documents/contracts "$app/"
awk '{print} $0=="[postgres]"{print "shards = [\"east\", \"west\"]"}' examples/documents/aiv.toml > "$app/aiv.toml"
policy=$("$kit" inspect "$app" --json | jq -er .access.policy)
"$kit" placement "$app" --postgres studio --key harbour | jq -e '.shard=="east"' >/dev/null
token=$(openssl rand -hex 32)
hash=$(printf '%s' "$token" | shasum -a 256 | cut -d' ' -f1)
AIV_IDENTITY_FILE="$work/directory"
printf '{"namespace":"studio","policy":"%s","tokens":{"%s":"actor"},"records":{"harbour":{"owner":"actor","members":[],"editors":[],"revision":0,"approvals":[]}}}' "$policy" "$hash" > "$AIV_IDENTITY_FILE"
export AIV_IDENTITY_FILE
AIV_KEY_FILE="$work/root.key"
"$kit" key new "$AIV_KEY_FILE" --postgres studio >/dev/null
POSTGRES_PASSWORD=$(openssl rand -hex 32)
secret=$(openssl rand -hex 32)
export POSTGRES_PASSWORD AIV_KEY_FILE
start_node() {
    name="$1"; shift
    docker run --rm -d --name "aiv-standby-$nonce-$name" --tmpfs /var/lib/postgresql:rw,nosuid,nodev,size=512m \
        --log-driver none -e POSTGRES_PASSWORD -e POSTGRES_USER=aiv -e POSTGRES_DB=trial \
        -p 127.0.0.1::5432 "$@" postgres:19-alpine
}
east=$(start_node east -p 127.0.0.1::5433)
west=$(start_node west)
sql() {
    docker exec -i "$1" psql -v ON_ERROR_STOP=1 -Atq -h 127.0.0.1 -p "$2" -U aiv -d trial
}
wait_db() {
    i=0
    until docker exec "$1" pg_isready -q -h 127.0.0.1 -p "$2" -U aiv -d trial 2>/dev/null; do
        i=$((i + 1)); test "$i" -lt 30; sleep 1
    done
}
port() { docker port "$1" "$2/tcp" | cut -d: -f2; }
install_node() (
    wait_db "$1" 5432
    printf "CREATE ROLE aiv_documents LOGIN NOINHERIT PASSWORD '%s';\n" "$secret" | sql "$1" 5432
    export AIV_SHARD="$2" AIV_ADMIN_DATABASE_URL="postgresql://aiv:$POSTGRES_PASSWORD@127.0.0.1:$(port "$1" 5432)/trial"
    "$kit" deploy "$app" --postgres studio >/dev/null
    "$kit" grants "$app" --postgres studio --expect 0 >/dev/null
)
install_node "$east" east
install_node "$west" west
echo 'Deployed two independent primaries.'
replica=$(docker run --rm -d --name "aiv-standby-$nonce-replica" \
    --network "container:$east" --tmpfs /var/lib/postgresql:rw,nosuid,nodev,size=512m \
    --log-driver none --entrypoint sh postgres:19-alpine -ec '
      mkdir -p "$PGDATA"
      chown postgres:postgres "$PGDATA"
      chmod 0700 "$PGDATA"
      gosu postgres pg_basebackup -U aiv -h 127.0.0.1 -p 5432 -D "$PGDATA" -R -X stream -c fast
      exec gosu postgres postgres -D "$PGDATA" -p 5433 -c listen_addresses="*"
    ')
wait_db "$replica" 5433
unset POSTGRES_PASSWORD
service() { printf '%s' "postgresql://aiv_documents:$secret@127.0.0.1:$(port "$1" "$2")/trial"; }
AIV_DATABASE_URL_EAST=$(service "$east" 5432)
AIV_DATABASE_URL_WEST=$(service "$west" 5432)
export AIV_DATABASE_URL_EAST AIV_DATABASE_URL_WEST
start_service() {
    : > "$work/address"
    "$kit" serve "$app" --postgres studio --port 0 > "$work/address" 2>"$work/serve.err" &
    pid=$!
    i=0
    while kill -0 "$pid" 2>/dev/null && ! test -s "$work/address"; do
        i=$((i + 1)); test "$i" -lt 120; sleep 0.1
    done
}
start_service
address=$(cat "$work/address")
case "$address" in http://127.0.0.1:*/) ;; *) exit 1 ;; esac
printf 'header = "Authorization: Bearer %s"\n' "$token" | curl -q --config - --noproxy '*' -sfS --max-time 10 -X PUT \
    -H 'Content-Type: application/json' --data '{"id":"init","version":0,"value":{"title":"Trial"}}' "$address"projects/harbour \
    | jq -e '.commit==true and .version==1' >/dev/null
stop_service
i=0
until [ "$(printf 'SELECT count(*) FROM aiv_tx_studio.ledger;' | sql "$replica" 5433)" = 1 ]; do
    i=$((i+1)); test "$i" -lt 10; sleep 1
done
state='SELECT pg_is_in_recovery(), (SELECT count(*) FROM aiv_tx_studio.ledger), (SELECT count(*) FROM pg_stat_wal_receiver WHERE status=$$streaming$$);'
primary_state=$(printf '%s\n' "$state" | sql "$east" 5432)
standby_state=$(printf '%s\n' "$state" | sql "$replica" 5433)
echo "recovery|rows|streaming   primary=$primary_state   standby=$standby_state"
test "$primary_state" = 'f|1|0'
test "$standby_state" = 't|1|1'
echo 'primary: serve accepted, a new frame streamed to the replica'
"$kit" build "$app" >/dev/null
verify() { AIV_SHARD=east AIV_DATABASE_URL="$AIV_DATABASE_URL_EAST" escript "$app/build/project.escript" --verify studio; }
selected() { AIV_SHARD=east AIV_DATABASE_URL="$AIV_DATABASE_URL_EAST" "$kit" audit "$app" --postgres studio --json "$@"; }
cluster() { "$kit" audit "$app" --postgres studio --json "$@"; }
evidence() { AIV_SHARD=west "$kit" evidence "$app" --postgres studio; }
verify | jq -e '.rows==1' >/dev/null
selected --active --deep | jq -e '.ok and .history_rows==1' >/dev/null
cluster --active --deep | jq -e '.ok and .history_rows==1' >/dev/null
evidence | jq -e '.controls.postgres.status=="pass" and .controls.postgres.history_rows==1' >/dev/null
echo 'primary: direct verify=pass selected=pass cluster=pass evidence=pass'
AIV_DATABASE_URL_EAST=$(service "$east" 5433)
start_service
test ! -s "$work/address"
if wait "$pid"; then exit 1; else echo "standby: serve exit=$?"; fi
pid=
reject() {
    if "$@" > "$work/output" 2>"$work/error"; then echo "unexpected success: $*"; exit 1; else echo "standby: $* exit=$?"; fi
}
reject verify
reject selected
reject selected --active --deep
reject cluster
reject cluster --active --deep
reject evidence
jq -e '.controls.postgres.status=="fail" and .controls.postgres.code=="P404"' "$work/output" >/dev/null
jq -c '.controls.postgres' "$work/output"
echo 'Verified the same encrypted shard on primary and standby.'
