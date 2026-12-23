#!/bin/sh
# Sourced only by the local demos. Keep all authority and test credentials
# temporary. Use a fixed allowlist for the role interpolated into setup SQL.
case "$demo" in
    examples/tasks) role=aiv_tasks; binding=AIV_TASKS_KEY ;;
    bench/web/parcels) role=aiv_parcels; binding=AIV_PARCELS_KEY ;;
    bench/web/stock|bench/web/stock-d) role=aiv_stock; binding=AIV_STOCK_KEY ;;
    *) exit 64 ;;
esac
export AIV_PRIVATE_TERMS="${AIV_PRIVATE_TERMS:-none}"
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_IDENTITY_FILE AIV_TASKS_KEY AIV_PARCELS_KEY AIV_STOCK_KEY AIV_TRACE
unset ERL_LIBS ERL_FLAGS ERL_AFLAGS ERL_ZFLAGS
kit=bin/aivk
engine=$(docker context inspect --format '{{.Endpoints.docker.Host}}')
case "$engine" in unix://*) ;; *) echo 'Select a local Docker context.' >&2; exit 1 ;; esac

work=$(mktemp -d /tmp/aiv-tasks.XXXXXXXX)
server=
cleanup() {
    result=$?
    trap - EXIT
    trap '' HUP INT TERM
    if [ -n "$server" ]; then
        kill "$server" 2>/dev/null || :
        wait "$server" 2>/dev/null || :
    fi
    if [ -s "$work/container" ]; then
        docker rm -f -v "$(cat "$work/container")" >/dev/null || result=1
    fi
    rm -rf "$work" || result=1
    exit "$result"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

# Keep the generated BEAM artifact in the private directory too.
project=$work/tasks
mkdir "$project"
cp "$demo/aiv.toml" "$project/"
cp -R "$demo/src" "$project/"
"$kit" inspect "$project" --json > "$work/inspect.json"
policy=$(jq -er '.access.policy' "$work/inspect.json")

admin=$(openssl rand -hex 24)
service=$(openssl rand -hex 24)
POSTGRES_PASSWORD=$admin docker run --rm -d --cidfile "$work/container" \
    -e POSTGRES_PASSWORD -e POSTGRES_USER=aiv -e POSTGRES_DB=tasks \
    -p 127.0.0.1::5432 postgres:19-alpine >/dev/null
container=$(cat "$work/container")
port=$(docker port "$container" 5432/tcp)
case "$port" in 127.0.0.1:*) ;; *) echo 'Expected a loopback database.' >&2; exit 1 ;; esac
i=0
until docker exec "$container" pg_isready -q -h 127.0.0.1 -U aiv -d tasks; do
    i=$((i + 1))
    if [ "$i" -gt 30 ]; then echo 'PostgreSQL startup timed out.' >&2; exit 1; fi
    sleep 1
done
# Feed the service password through stdin. Keep it out of process arguments.
if ! docker exec -i "$container" psql -X -q -v ON_ERROR_STOP=1 -U aiv -d tasks \
    > "$work/role.log" 2>&1 <<SQL
CREATE ROLE $role LOGIN NOINHERIT PASSWORD '$service';
SQL
then
    echo 'Could not create the task service login.' >&2
    exit 1
fi

client() {
    token=$(openssl rand -hex 32)
    cat > "$work/$1.curl" <<CURL
noproxy = "*"
proto = "=http"
silent
show-error
fail
max-time = 10
header = "Authorization: Bearer $token"
header = "Content-Type: application/json"
CURL
    printf '%s' "$token" | openssl dgst -sha256 -r | cut -d ' ' -f1
}
owner=$(client owner)
member=$(client member)
AIV_IDENTITY_FILE=$work/identity.json
cat > "$AIV_IDENTITY_FILE" <<JSON
{"namespace":"tasks","policy":"$policy","tokens":{"$owner":"alice","$member":"bob"},
 "records":{"demo":{"owner":"alice","members":["bob"],"editors":[],"revision":0,"approvals":[]}}}
JSON

storage_key=$(openssl rand -hex 32)
export "$binding=$storage_key"
unset storage_key
AIV_ADMIN_DATABASE_URL="postgresql://aiv:$admin@$port/tasks"
export AIV_ADMIN_DATABASE_URL AIV_IDENTITY_FILE
"$kit" deploy "$project" --postgres tasks >/dev/null
"$kit" grants "$project" --postgres tasks --expect 0 >/dev/null
unset admin AIV_ADMIN_DATABASE_URL
AIV_DATABASE_URL="postgresql://$role:$service@$port/tasks" \
    "$kit" serve "$project" --postgres tasks --port 0 > "$work/address" &
server=$!
unset service "$binding" AIV_IDENTITY_FILE
i=0
until [ -s "$work/address" ]; do
    i=$((i + 1))
    if ! kill -0 "$server" 2>/dev/null || [ "$i" -gt 30 ]; then
        echo 'The task service did not start.' >&2
        exit 1
    fi
    sleep 1
done
base=$(head -n 1 "$work/address")
printf '%s\n' "$base" | grep -Eq '^http://127\.0\.0\.1:[0-9]+/$'
