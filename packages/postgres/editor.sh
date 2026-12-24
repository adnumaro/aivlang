#!/bin/sh
# One loopback Aiv listener serves the HTML, stylesheet and JSON resource.
set +x
set -eu
umask 077
fail() { echo "$1" >&2; exit 1; }
[ "$#" -le 1 ] || fail 'Usage: sh packages/postgres/editor.sh [PROJECT]'
source_dir=${1:-examples/editor}
case "$source_dir" in /*) ;; *) source_dir=$PWD/$source_dir ;; esac
case "${DOCKER_HOST:-}" in ''|unix://*) ;; *) fail 'Use a local Docker socket.' ;; esac
case "$(docker context inspect --format '{{.Endpoints.docker.Host}}')" in
    unix://*) ;; *) fail 'Select a local Docker context.' ;;
esac
export AIV_PRIVATE_TERMS="${AIV_PRIVATE_TERMS:-none}"
unset AIV_TEST_DATABASE_URL AIV_DATABASE_URL AIV_ADMIN_DATABASE_URL AIV_IDENTITY_FILE \
    AIV_EDITORIAL_KEY AIV_PG_CA_FILE AIV_SHARD AIV_TRACE owner admin service storage_key login
unset ERL_LIBS ERL_FLAGS ERL_AFLAGS ERL_ZFLAGS
kit=bin/aivk
work=$(mktemp -d /tmp/aiv-editor.XXXXXXXX)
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

project=$work/editor
mkdir "$project"
cp -R "$source_dir/aiv.toml" "$source_dir/src" "$source_dir/contracts" "$project/"
"$kit" inspect "$project" --json > "$work/inspect.json"
# The local seed, login and launch route belong to this starter only.
policy=$(jq -er 'select(.web.ui.path == "/pages/{key}/ui" and
    .web.ui.transport == "https" and .web.ui.postgres == "embedded" and
    .storage.role == "aiv_editorial" and .storage.encryption.key_env == "AIV_EDITORIAL_KEY")
    | .access.policy' "$work/inspect.json") || fail 'Use an Aiv UI editor with the starter route, role and key setting.'

# A fresh, short-lived localhost leaf. Never modify a system trust store.
openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=localhost \
    -addext subjectAltName=DNS:localhost -addext basicConstraints=critical,CA:FALSE \
    -addext extendedKeyUsage=serverAuth -keyout "$work/key.pem" -out "$work/cert.pem" \
    2>"$work/openssl.log" || fail 'Cannot create the temporary localhost certificate. Use OpenSSL 3.'
cat > "$work/https.json" <<JSON
{"host":"localhost","bind":"127.0.0.1","cert_file":"$work/cert.pem","key_file":"$work/key.pem"}
JSON
chmod 600 "$work/key.pem" "$work/cert.pem" "$work/https.json"

admin=$(openssl rand -hex 24)
service=$(openssl rand -hex 24)
POSTGRES_PASSWORD=$admin docker run --rm -d --cidfile "$work/container" \
    -e POSTGRES_PASSWORD -e POSTGRES_USER=aiv -e POSTGRES_DB=editor \
    -p 127.0.0.1::5432 postgres:19-alpine >/dev/null
container=$(cat "$work/container")
db=$(docker port "$container" 5432/tcp)
printf '%s\n' "$db" | grep -Eq '^127\.0\.0\.1:[0-9]+$' || fail 'Expected a loopback database.'
i=0
until docker exec "$container" pg_isready -q -h 127.0.0.1 -U aiv -d editor; do
    i=$((i + 1))
    [ "$i" -le 30 ] || fail 'PostgreSQL startup timed out.'
    sleep 1
done
# The only substitution in setup SQL is a freshly generated hex password.
if ! docker exec -i "$container" psql -X -q -v ON_ERROR_STOP=1 -U aiv -d editor \
    > "$work/role.log" 2>&1 <<SQL
CREATE ROLE aiv_editorial LOGIN NOINHERIT PASSWORD '$service';
SQL
then
    fail 'Could not create the editor service login.'
fi

owner=$(openssl rand -hex 32)
printf '%s' "$owner" > "$work/owner.token"
editor=$(openssl rand -hex 32)
printf '%s' "$editor" > "$work/editor.token"
unset editor
writer=$(openssl dgst -sha256 -r "$work/editor.token" | cut -d ' ' -f1)
digest=$(openssl dgst -sha256 -r "$work/owner.token" | cut -d ' ' -f1)
cat > "$work/identity.json" <<JSON
{"namespace":"editor","policy":"$policy","tokens":{"$digest":"alice","$writer":"bob"},
 "records":{"demo":{"owner":"alice","members":[],"editors":["bob"],"revision":0,"approvals":[]}}}
JSON
storage_key=$(openssl rand -hex 32)
(
    export AIV_IDENTITY_FILE="$work/identity.json" AIV_EDITORIAL_KEY="$storage_key"
    export AIV_ADMIN_DATABASE_URL="postgresql://aiv:$admin@$db/editor"
    "$kit" deploy "$project" --postgres editor >/dev/null
    "$kit" grants "$project" --postgres editor --expect 0 >/dev/null
)
unset admin
login="postgresql://aiv_editorial:$service@$db/editor"
unset service
AIV_DATABASE_URL=$login AIV_IDENTITY_FILE=$work/identity.json AIV_EDITORIAL_KEY=$storage_key \
    "$kit" serve "$project" --postgres editor --port 0 \
    --https "$work/https.json" > "$work/address" &
server=$!
i=0
until [ -s "$work/address" ]; do
    i=$((i + 1))
    if ! kill -0 "$server" 2>/dev/null || [ "$i" -gt 30 ]; then
        fail 'The HTTPS editor did not start.'
    fi
    sleep 1
done
base=$(head -n 1 "$work/address")
printf '%s\n' "$base" | grep -Eq '^https://localhost(:[0-9]+)?/$' || fail 'Expected a localhost HTTPS listener.'
url=${base}pages/demo

# Pass the token through stdin, never through an argument or URL.
printf 'header = "Authorization: Bearer %s"\n' "$owner" | \
    curl -q --config - --noproxy '*' --proto '=https' --ipv4 --http1.1 \
    --cacert "$work/cert.pem" --max-time 10 --silent --show-error --fail \
    --request PUT --header 'Content-Type: application/json' \
    --data '{"id":"seed","version":0,"value":{"title":"The lighthouse at dusk","body":"At sunset the last ferry left the island.\n\nFrom the lantern room, Mara watched a second light appear on the water.","stage":"draft","notes":"Private draft"}}' \
    "$url" > "$work/receipt"
unset owner
jq -e '. == {"commit":true,"id":"seed","key":"demo","version":1}' "$work/receipt" >/dev/null
AIV_DATABASE_URL=$login AIV_IDENTITY_FILE=$work/identity.json AIV_EDITORIAL_KEY=$storage_key \
    "$kit" audit "$project" --postgres editor --active --deep --json \
    > "$work/audit.json"
unset login storage_key
jq -e '.ok and .active_directory_match and .history_rows == 1' "$work/audit.json" >/dev/null

printf 'Editor URL %s/ui\n' "$url"
printf 'Owner token file %s/owner.token\n' "$work"
printf 'Editor token file %s/editor.token\n' "$work"
printf 'TLS certificate %s/cert.pem\n' "$work"
echo 'Trust this certificate only in an isolated test client. Keep both tokens private.'
echo 'Press Ctrl-C to remove the editor, database and temporary files.'
wait "$server"
