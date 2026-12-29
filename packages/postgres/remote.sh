#!/bin/sh
# A real Linux deployment with a TCP balancer and no shared network namespace.
set +x
set -eu
umask 077
fail() { echo "$1" >&2; exit 1; }
case "$(docker context inspect --format '{{.Endpoints.docker.Host}}')" in
    unix://*) ;; *) fail 'Select a local Docker context.' ;;
esac
case "${DOCKER_HOST:-}" in ''|unix://*) ;; *) fail 'Use a local Docker socket.' ;; esac
export AIV_PRIVATE_TERMS=none
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_PG_CA_FILE AIV_PG_KEY_EXCHANGE AIV_SHARD AIV_TRACE
unset ERL_LIBS ERL_AFLAGS ERL_ZFLAGS
export ERL_FLAGS="+S 1:1 +A 1" COPYFILE_DISABLE=1
kit=${AIVK:-bin/aivk}
pg=postgres:19-alpine@sha256:c11abae8b93955fd349fc6aa13cb13b950b8dd7a9317ed11d48f87446a2e641b
otp=erlang:29-slim@sha256:bef861ec135904f9e0e3db5544764ae70e2b537c0ca2eb6cab24f19365497288
proxy=haproxy:3.2-alpine@sha256:b0277d2d1dd31051fc74fe5f81b3ed1c9df10046b43a5ec3cf7eb3ce1e7a7d62
work=$(mktemp -d)
network=
volume=
cleanup() {
    result=$?
    trap - EXIT
    trap '' HUP INT TERM
    for file in "$work"/*.cid; do
        [ -s "$file" ] || continue
        id=$(cat "$file")
        docker stop -t 2 "$id" >/dev/null || result=1
        docker rm -v "$id" >/dev/null || result=1
    done
    if [ -n "$network" ]; then docker network rm "$network" >/dev/null || result=1; fi
    if [ -n "$volume" ]; then docker volume rm "$volume" >/dev/null || result=1; fi
    rm -r "$work" || result=1
    exit "$result"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

# The HTTP and database authorities are independent. Send only the needed
# credentials to each container, through stdin to a private in-memory mount.
certificate() (
    cd "$work"
    openssl req -new -x509 -newkey rsa:2048 -nodes -days 1 -subj "/CN=$1 CA" \
        -addext basicConstraints=critical,CA:TRUE -keyout "$1.ca.key" -out "$1.ca" 2>/dev/null
    openssl req -new -newkey rsa:2048 -nodes -subj "/CN=$1.test" \
        -keyout "$1.key" -out "$1.csr" 2>/dev/null
    printf 'subjectAltName=%s\nextendedKeyUsage=serverAuth\n' "$2" > "$1.ext"
    openssl x509 -req -in "$1.csr" -CA "$1.ca" -CAkey "$1.ca.key" \
        -set_serial 1 -days 1 -extfile "$1.ext" -out "$1.crt" 2>/dev/null
)
certificate db 'DNS:db.test,DNS:localhost'
certificate app 'DNS:app.test'
mkdir "$work/project"
cp -R examples/tasks/src examples/tasks/contracts examples/tasks/aiv.toml "$work/project/"
policy=$("$kit" inspect "$work/project" --json | jq -er .access.policy)
"$kit" bundle "$work/project" --out "$work/service"
token=$(openssl rand -hex 32)
hash=$(printf '%s' "$token" | openssl dgst -sha256 -r | cut -d ' ' -f1)
printf 'header = "Authorization: Bearer %s"\n' "$token" > "$work/client"
export AIV_IDENTITY_FILE="$work/directory" AIV_PG_CA_FILE="$work/db.ca"
printf '{"namespace":"tasks","policy":"%s","tokens":{"%s":"alice"},"records":{"demo":{"owner":"alice","members":[],"editors":[],"revision":0,"approvals":[]}}}' \
    "$policy" "$hash" > "$AIV_IDENTITY_FILE"
echo '{"bind":"0.0.0.0","host":"app.test","cert_file":"/tmp/app.crt","key_file":"/tmp/app.key"}' > "$work/https"
AIV_TASKS_KEY=$(openssl rand -hex 32)
export AIV_TASKS_KEY
admin=$(openssl rand -hex 32)
service=$(openssl rand -hex 32)
printf '%s' "$admin" > "$work/admin"
printf '%s' "$service" > "$work/service-password"
printf '%s' "$AIV_TASKS_KEY" > "$work/storage"
printf 'local all all trust\nhostssl all all all scram-sha-256\n' > "$work/pg_hba.conf"
network=$(docker network create "aiv-remote-$(openssl rand -hex 8)")
volume=$(docker volume create)
deliver() {
    recipient=$1; shift
    tar --format=ustar -C "$work" -cf - "$@" | docker exec -i "$recipient" sh -ec '
        cd /tmp
        umask 077
        tar -xf -
        touch ready
    '
}
address() { docker inspect --format '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "$1"; }
port() { docker port "$1" "$2/tcp" | cut -d: -f2; }
# Reserve the replacement IP before stopping the original. Neither
# PostgreSQL process touches the shared volume until it receives "ready".
reserve_database() {
    docker run -d --cidfile "$work/$1.cid" --network "$network" \
        --network-alias db.test --network-alias wrong.test -p 127.0.0.1::5432 \
        -e POSTGRES_USER=aiv -e POSTGRES_DB=tasks --tmpfs /tmp:mode=1777 -v "$volume:/var/lib/postgresql" --log-driver none \
        --entrypoint sh "$pg" -ec '
        cd /tmp
        until test -f ready; do sleep 0.1; done
        chown postgres:postgres db.crt db.key pg_hba.conf
        export POSTGRES_PASSWORD_FILE=/tmp/admin
        exec docker-entrypoint.sh postgres -c ssl=on -c ssl_cert_file=/tmp/db.crt \
            -c ssl_key_file=/tmp/db.key -c hba_file=/tmp/pg_hba.conf
    '
}
start_database() {
    db=$1
    deliver "$db" admin db.crt db.key pg_hba.conf
    i=0
    until docker exec "$db" pg_isready -q -h 127.0.0.1 -U aiv -d tasks; do
        i=$((i + 1))
        [ "$(docker inspect --format '{{.State.Running}}' "$db")" = true ] || fail 'PostgreSQL exited before readiness.'
        [ "$i" -lt 45 ] || fail 'PostgreSQL startup timed out.'
        sleep 1
    done
    host="localhost:$(port "$db" 5432)/tasks"
}
sql() { docker exec -i "$db" psql -X -qAt -v ON_ERROR_STOP=1 -U aiv -d tasks "$@"; }
start_database "$(reserve_database first)"
if ! printf "CREATE ROLE aiv_tasks LOGIN NOINHERIT PASSWORD '%s';\n" "$service" | sql >/dev/null 2>&1; then
    fail 'Could not create the disposable database login.'
fi
export AIV_ADMIN_DATABASE_URL="postgresql://aiv:$admin@$host"
# PostgreSQL offers no hybrid key exchange by itself. The setting stays with its data.
export AIV_PG_KEY_EXCHANGE=hybrid
if "$kit" deploy "$work/project" --postgres tasks > "$work/admin.log" 2>&1; then
    fail 'Kit accepted a classical key exchange.'
fi
grep -q P440 "$work/admin.log" || fail 'Expected a refusal of the key exchange.'
sql -c "ALTER SYSTEM SET ssl_groups = 'X25519MLKEM768:X25519:prime256v1'" -c 'SELECT pg_reload_conf()' >/dev/null
if AIV_PG_CA_FILE="$work/app.ca" "$kit" deploy "$work/project" --postgres tasks > "$work/admin.log" 2>&1; then
    fail 'Kit accepted an untrusted database issuer.'
fi
grep -q P402 "$work/admin.log" || fail 'Expected a Kit connection refusal.'
"$kit" deploy "$work/project" --postgres tasks >/dev/null
"$kit" grants "$work/project" --postgres tasks --expect 0 >/dev/null
unset AIV_ADMIN_DATABASE_URL
for n in 1 2 3; do
    id=$(docker run -d --cidfile "$work/web$n.cid" --network "$network" --network-alias "app$n" \
        --read-only --tmpfs /tmp:uid=10001,gid=10001,mode=0700 --user 10001:10001 \
        --security-opt no-new-privileges --cap-drop ALL -e HOME=/tmp -e ERL_FLAGS \
        --entrypoint sh "$otp" -ec '
        cd /tmp
        until test -f ready; do sleep 0.1; done
        export AIV_TASKS_KEY=$(cat storage) AIV_IDENTITY_FILE=/tmp/directory AIV_PG_CA_FILE=/tmp/db.ca AIV_PG_KEY_EXCHANGE=hybrid
        export AIV_DATABASE_URL="postgresql://aiv_tasks:$(cat service-password)@db.test:5432/tasks"
        exec escript service/app.escript --postgres tasks --port 8443 --https /tmp/https
    ')
    deliver "$id" directory service-password storage db.ca app.ca app.crt app.key https service/app.escript
done
for n in 1 2 3; do
    i=0
    until docker logs "$(cat "$work/web$n.cid")" 2>&1 | grep -Fxq 'https://app.test:8443/'; do
        i=$((i + 1))
        [ "$(docker inspect --format '{{.State.Running}}' "$(cat "$work/web$n.cid")")" = true ] || fail "Service $n failed to start."
        [ "$i" -lt 30 ] || fail "Service $n failed to start."
        sleep 1
    done
done
check_tls() {
    i=0
    until [ "$(sql -c "SELECT count(DISTINCT client_addr),bool_and(ssl) FROM pg_stat_activity JOIN pg_stat_ssl USING(pid) WHERE usename='aiv_tasks'")" = '3|t' ]; do
        i=$((i+1))
        [ "$i" -lt 45 ] || fail 'Expected three distinct TLS clients.'
        sleep 1
    done
}
check_tls

# Exercise one additional copy of the exact archive as a short-lived
# transaction pipe. Only the DNS alias or trust root changes in each case.
probe() {
    docker exec "$id" sh -ec '
        cd /tmp
        export AIV_TASKS_KEY=$(cat storage) AIV_IDENTITY_FILE=/tmp/directory AIV_PG_CA_FILE="/tmp/$2"
        export AIV_DATABASE_URL="postgresql://aiv_tasks:$(cat service-password)@$1:5432/tasks"
        exec timeout 25 escript service/app.escript --postgres tasks
    ' sh "$1" "$2" </dev/null > "$work/probe.out" 2> "$work/probe.err"
}
refuse() {
    if probe "$@"; then fail 'Wrong TLS peer accepted.'; else status=$?; fi
    [ "$status" = 74 ] || fail 'Unexpected TLS probe failure.'
}
# Check both DNS names reach the same server before testing the mismatch.
for alias in db.test wrong.test; do
    [ "$(docker exec "$id" getent ahostsv4 "$alias" | awk 'NR==1 {print $1}')" = "$(address "$db")" ] || fail 'Test DNS resolution failed.'
done
probe db.test db.ca
refuse wrong.test db.ca
refuse db.test app.ca
probe db.test db.ca
echo 'Three TLS clients. The Kit refused the untrusted CA. The bundle refused the wrong DNS identity and untrusted CA.'

# The balancer only relays TCP. End-to-end HTTPS and the exact Host header
# are checked by the client and the three Aiv instances respectively.
lb=$(docker run -d --cidfile "$work/proxy.cid" --network "$network" -p 127.0.0.1::8443 \
    --entrypoint sh --read-only --tmpfs /tmp "$proxy" -ec '
    cat >/tmp/balance.cfg <<EOF
global
    log stdout format raw local0
    nbthread 1
defaults
    mode tcp
    log global
    timeout connect 3s
    timeout client 15s
    timeout server 15s
listen tasks
    bind :8443
    balance roundrobin
    log-format "served=%s"
    server one app1:8443
    server two app2:8443
    server three app3:8443
EOF
    exec haproxy -db -f /tmp/balance.cfg
')
endpoint="app.test:8443:127.0.0.1:$(port "$lb" 8443)"
request() {
    curl -q --config "$work/client" --noproxy '*' -sfS --max-time 12 --http1.1 \
        --connect-to "$endpoint" --cacert "$work/app.ca" -H 'Content-Type: application/json' \
        "$@" https://app.test:8443/tasks/demo
}
routes() { docker logs "$lb" 2>/dev/null | grep '^served='; }
routed() {
    i=0
    until [ "$(routes | wc -l)" -ge "$1" ]; do
        i=$((i + 1))
        [ "$i" -lt 20 ] || fail 'Proxy request log incomplete.'
        sleep 0.1
    done
    for name in one two three; do
        routes | tail -3 | grep -Fxq "served=$name" || fail "Missing proxy backend $name."
    done
}
create='{"id":"create","version":0,"value":{"title":"Trial","effort":9,"status":"Open","notes":"Private"}}'
close='{"id":"finish","version":1,"value":{"title":"Trial","effort":9,"status":"Done","notes":"Private"}}'
i=0
until request -X PUT --data "$create" > "$work/receipt" 2>/dev/null; do
    i=$((i + 1))
    [ "$i" -lt 10 ] || fail 'Initial HTTPS write failed.'
    sleep 1
done
jq -e '.commit and .id=="create" and .key=="demo" and .version==1' "$work/receipt" >/dev/null
request | jq -e '.version==1 and .value.status=="Open"' >/dev/null
request -X PUT --data "$create" | jq -es --slurpfile saved "$work/receipt" '. == $saved' >/dev/null
routed 3
[ "$(request -H 'Host: wrong.test:8443' -o /dev/null -w '%{http_code}' 2>/dev/null)" = 400 ] || fail 'Unexpected Host accepted.'
before=$(routes | wc -l)
[ "$(sql -c 'SELECT count(*) FROM aiv_tx_tasks.ledger')" = 1 ]
echo 'Three backends confirmed the same encrypted task through the TCP proxy.'

old=$(address "$db")
replacement=$(reserve_database next)
new=$(address "$replacement")
[ -n "$new" ] && [ -n "$old" ] && [ "$new" != "$old" ] || fail 'Expected the database address to change.'
docker stop -t 15 "$db" >/dev/null
start_database "$replacement"
# Idle pool slots reconnect on checkout. Give every backend a read before
# counting database sessions. Each read must succeed on its first attempt.
for n in 1 2 3; do
    request | jq -e '.version==1 and .value.status=="Open"' >/dev/null
done
routed "$((before + 3))"
check_tls
request -X PUT --data "$close" | jq -e '.commit and .id=="finish" and .version==2' >/dev/null
request -X PUT --data "$create" | jq -es --slurpfile saved "$work/receipt" '. == $saved' >/dev/null
request | jq -e '.version==2 and .value.status=="Done"' >/dev/null
routed "$((before + 6))"
[ "$(sql -c 'SELECT count(*) FROM aiv_tx_tasks.ledger')" = 2 ]
AIV_DATABASE_URL="postgresql://aiv_tasks:$service@$host" \
    "$kit" audit "$work/project" --postgres tasks --active --deep --json | \
    jq -e '.ok and .history_rows==2 and .key_exchange=="X25519MLKEM768"' >/dev/null
echo 'New PostgreSQL IP, same data. Three running services recovered without restart. Two revisions and the original receipt verified.'
